// SPDX-License-Identifier: MIT
// Wing Structure's definition made from the panel and loaded back, and what
// the model answers about it (WingStructureInputs.hpp, mitcad#7196).
#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QObject>
#include <QRegularExpression>

#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "AirfoilInputs.hpp"
#include "WingStructureInputs.hpp"
#include "WingStructureRows.hpp"

namespace mitcad::cmd {

using namespace wingstructure;

namespace wingstructure {

QString str(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

bool isZero(const QString& expression) {
  static const QRegularExpression pattern(
      QStringLiteral(R"(^\s*[-+]?(?:0+(?:[.,]0*)?|[.,]0+)\s*[^\s\d=()+*/,.-]*\s*$)"));
  return pattern.match(expression).hasMatch();
}

// Whether a value says no more than what the definition means without it:
// `plain` ("0 mm", "100 %") as a bare number that is no parameter of its
// own. One with a parameter stays, other features may use it.
static bool isPlain(const CommandState& state, const QString& key, const QString& plain) {
  if (!state.parameterName(key).isEmpty()) {
    return false;
  }
  const QString expression = state.expression(key);
  if (isZero(plain)) {
    return isZero(expression);
  }
  const auto bare = [](QString text) { return text.remove(QLatin1Char(' ')).remove(QChar(0x00A0)); };
  return bare(expression) == bare(plain);
}

void putUnlessPlain(QJsonObject& into, const QString& field, const CommandState& state, const QString& key,
                    const QString& plain) {
  if (!isPlain(state, key, plain)) {
    into.insert(field, state.expression(key));
  }
}

void putGiven(QJsonObject& into, const QString& field, const CommandState& state, const QString& key) {
  if (!state.text(key).trimmed().isEmpty()) {
    into.insert(field, state.expression(key));
  }
}

void putMaterial(QJsonObject& into, const CommandState& state, const QString& key, const QString& field) {
  const QString material = state.choice(key);
  if (!material.isEmpty() && material != kNoMaterial && material != kInherited) {
    into.insert(field, material);
  }
}

// As CommandSupport's loadValue.
void loadSlot(CommandState& state, const QString& key, const QJsonValue& slot, const QString& owner,
              const CommandContext& context) {
  if (slot.isNull() || slot.isUndefined()) {
    return;
  }
  const QString text = context.valueText(slot, owner);
  state.setText(key, text);
  if (slot.isString() && text != slot.toString()) {
    state.setParameterName(key, slot.toString());
  }
}

QJsonArray chosenIn(const CommandState& state, const QString& list, const QString& child) {
  QJsonArray chosen;
  for (int i = 0; i < state.rows(list); ++i) {
    const QString value = state.row(list, i).choice(child);
    if (!value.isEmpty() && !chosen.contains(value)) {
      chosen.append(value);
    }
  }
  return chosen;
}

void loadChosen(CommandState& state, const QString& list, const QString& child, const QJsonArray& values) {
  state.setRows(list, static_cast<int>(values.size()));
  for (int i = 0; i < values.size(); ++i) {
    state.setChoice(CommandState::rowKey(list, i, child), values.at(i).toString());
  }
}

} // namespace wingstructure

namespace {

// The places of a rib group: its positions, or its extra ribs, which say
// their panel too.
QJsonArray placesOf(const CommandState& state, const QString& list, bool ofPanels) {
  QJsonArray places;
  for (int i = 0; i < state.rows(list); ++i) {
    const CommandState row = state.row(list, i);
    QJsonObject place{{QStringLiteral("id"), row.text(kPlaceId)}};
    if (ofPanels) {
      place.insert(kPanel, row.choice(kPanel));
    }
    const QString by = row.choice(kPlaceBy) == kByRatio ? kPlaceRatio : kPlaceDistance;
    place.insert(by, row.expression(by));
    places.append(place);
  }
  return places;
}

void loadPlaces(CommandState& state, const QString& list, const QJsonArray& places, const QString& owner,
                const CommandContext& context) {
  state.setRows(list, static_cast<int>(places.size()));
  for (int i = 0; i < places.size(); ++i) {
    const QJsonObject place = places.at(i).toObject();
    const auto key = [&list, i](const QString& id) { return CommandState::rowKey(list, i, id); };
    const QString id = str(place, "id");
    state.setText(key(kPlaceId), id);
    if (id.mid(1).toInt() > state.text(kRibLastPlace).toInt()) {
      state.setText(kRibLastPlace, id.mid(1));
    }
    state.setChoice(key(kPanel), str(place, "panel"));
    const bool byRatio = place.contains(kPlaceRatio);
    state.setChoice(key(kPlaceBy), byRatio ? kByRatio : kByDistance);
    state.setText(key(kPlaceDistance), QStringLiteral("0 mm"));
    state.setText(key(kPlaceRatio), QStringLiteral("50 %"));
    if (byRatio) {
      loadRatio(state, key(kPlaceRatio), place.value(kPlaceRatio), owner, context);
    } else {
      loadSlot(state, key(kPlaceDistance), place.value(kPlaceDistance), owner, context);
    }
  }
}

// The orientation of a group (`rib_`) or a single rib (`own_`); empty for
// the group's.
QJsonObject orientationOf(const CommandState& state, const QString& prefix) {
  const QString type = state.choice(prefix + kOrientation);
  if (type.isEmpty() || type == kInherited) {
    return {};
  }
  QJsonObject orientation{{QStringLiteral("type"), type}};
  if (type == QStringLiteral("spar")) {
    orientation.insert(kSpar, state.choice(prefix + kOrientationSpar));
  } else if (type == QStringLiteral("angle")) {
    orientation.insert(QStringLiteral("angle"), state.expression(prefix + kOrientationAngle));
  }
  return orientation;
}

void loadOrientation(CommandState& state, const QString& prefix, const QJsonObject& orientation, const QString& owner,
                     const CommandContext& context) {
  const QString type = str(orientation, "type");
  if (type.isEmpty()) {
    return;
  }
  state.setChoice(prefix + kOrientation, type);
  state.setChoice(prefix + kOrientationSpar, str(orientation, "spar"));
  loadSlot(state, prefix + kOrientationAngle, orientation.value(QStringLiteral("angle")), owner, context);
}

// The lengths a group and a single rib have under the definition's names.
QStringList shapeLengths() { return {kLeadingSetback, kTrailingSetback, kClearance}; }

QJsonObject sparEnd(const CommandState& state, const QString& prefix) {
  const QString at = state.choice(prefix + kAt) == kByDistance ? kAtDistance : kAtRatio;
  const QString chord = state.choice(prefix + kChord) == kByDistance ? kChordDistance : kChordRatio;
  return {{kPanel, state.choice(prefix + kPanel)},
          {at, state.expression(prefix + at)},
          {chord, state.expression(prefix + chord)}};
}

void loadSparEnd(CommandState& state, const QString& prefix, const QJsonObject& end, const QString& owner,
                 const CommandContext& context) {
  state.setChoice(prefix + kPanel, str(end, "panel"));
  const bool distance = end.contains(kAtDistance);
  const bool fromEdge = end.contains(kChordDistance);
  state.setChoice(prefix + kAt, distance ? kByDistance : kByRatio);
  state.setChoice(prefix + kChord, fromEdge ? kByDistance : kByRatio);
  if (distance) {
    loadSlot(state, prefix + kAtDistance, end.value(kAtDistance), owner, context);
  } else {
    loadRatio(state, prefix + kAtRatio, end.value(kAtRatio), owner, context);
  }
  if (fromEdge) {
    loadSlot(state, prefix + kChordDistance, end.value(kChordDistance), owner, context);
  } else {
    loadRatio(state, prefix + kChordRatio, end.value(kChordRatio), owner, context);
  }
}

std::vector<gp_Pnt> pointsOf(const QJsonArray& list) {
  std::vector<gp_Pnt> points;
  for (const QJsonValue& entry : list) {
    const QJsonArray xyz = entry.toArray();
    if (xyz.size() == 3) {
      points.emplace_back(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
    }
  }
  return points;
}

// The middle of some points; none of none.
std::optional<gp_Pnt> middleOf(const std::vector<gp_Pnt>& points) {
  gp_XYZ sum(0.0, 0.0, 0.0);
  for (const gp_Pnt& point : points) {
    sum += point.XYZ();
  }
  return points.empty() ? std::nullopt
                        : std::optional<gp_Pnt>(gp_Pnt(sum / static_cast<double>(points.size())));
}

// A body of edge stock, a skin, a joint or a control surface. A hinge's has
// neither lines nor a place: its surface's are enough.
WingStructureInfo::Part::Member partMember(const QJsonObject& from) {
  WingStructureInfo::Part::Member member;
  member.body = static_cast<qint64>(from.value(QStringLiteral("body")).toDouble(-1.0));
  member.mirrored = from.value(QStringLiteral("mirrored")).toBool();
  std::vector<gp_Pnt> ends; // a point on each end's line, over against each other
  for (const QJsonValue& line : from.value(QStringLiteral("outline")).toArray()) {
    member.lines.push_back(pointsOf(line.toArray()));
    if (!member.lines.back().empty()) {
      ends.push_back(member.lines.back().front());
    }
  }
  // Between the first line and the last: on the part, where the middle of all
  // of a skin's points would be inside the wing.
  if (!ends.empty()) {
    member.at = middleOf({ends.front(), ends.back()});
  }
  for (const char* field : {"axis", "hinge_line"}) {
    std::vector<gp_Pnt> line = pointsOf(from.value(QLatin1String(field)).toArray());
    if (!line.empty()) {
      member.at = middleOf(line);
      member.lines.push_back(std::move(line));
    }
  }
  return member;
}

QStringList textsOf(const QJsonArray& list) {
  QStringList texts;
  for (const QJsonValue& entry : list) {
    texts << entry.toString();
  }
  return texts;
}

// Shares of a stretch closer than this are one, as in the model
// (core/wing/src/layout.rs).
constexpr double kSameShare = 1e-6;

// The key of a rib inside a stretch: "r1:p1.", 3, "+:m".
struct InsideKey {
  QString before;
  int place = 0;
  QString after;
};

std::optional<InsideKey> insideKey(const QString& key) {
  static const QRegularExpression pattern(QStringLiteral(R"(^(r\d+:p\d+\.)(\d+)(\+?(?::m)?)$)"));
  const QRegularExpressionMatch match = pattern.match(key);
  if (!match.hasMatch()) {
    return std::nullopt;
  }
  return InsideKey{match.captured(1), match.captured(2).toInt(), match.captured(3)};
}

} // namespace

// ---------------------------------------------------------------------------
// The wing

QString WingSource::panelName(const QString& id) const {
  for (const auto& panel : panels) {
    if (panel.first == id) {
      return panel.second;
    }
  }
  return QObject::tr("Removed panel");
}

WingSource readWingSource(const QJsonObject& feature, const CommandContext& context) {
  WingSource source;
  source.uid = str(feature, "uid");
  source.component = str(feature, "component");
  const QJsonObject def =
      feature.contains(QStringLiteral("def")) ? feature.value(QStringLiteral("def")).toObject() : feature;
  const QJsonArray sections = def.value(QStringLiteral("sections")).toArray();
  for (const QJsonValue& entry : sections) {
    const QJsonObject section = entry.toObject();
    const QString id = str(section, "id");
    const QString name = str(section, "name");
    source.panels.append({id, name.isEmpty() ? QObject::tr("Panel %1").arg(id.mid(1)) : name});
  }
  if (sections.isEmpty()) {
    source.panels.append({QStringLiteral("p1"), QObject::tr("Panel %1").arg(1)});
  }
  source.bothHalves = str(def, "symmetry") == QStringLiteral("both");
  try {
    const QString chord = context.valueText(def.value(QStringLiteral("root_chord")), source.uid);
    source.rootChord = context
                           .queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                         {QStringLiteral("expression"), chord},
                                         {QStringLiteral("kind"), QStringLiteral("length")}})
                           .value(QStringLiteral("value"))
                           .toDouble();
  } catch (const std::exception&) {
    source.rootChord = 0.0; // the spacing keeps its default
  }
  return source;
}

// ---------------------------------------------------------------------------
// The model's answer

std::optional<qint64> wingStructureBodyNumber(const QString& uid) {
  const qsizetype at = uid.lastIndexOf(QStringLiteral(".b"));
  bool number = false;
  const qint64 value = at < 0 ? 0 : uid.mid(at + 2).toLongLong(&number);
  return number && value >= 0 ? std::optional<qint64>(value) : std::nullopt;
}

std::optional<WingStructureBody> WingStructureBody::of(qint64 number) {
  if (number < 0) {
    return std::nullopt;
  }
  WingStructureBody body;
  if (number == 0) {
    return body;
  }
  // The parts beside the ribs and the spars, of four classes.
  constexpr qint64 kParts = 1000000000;
  if (number >= kParts) {
    static constexpr Kind kinds[] = {Kind::Edge, Kind::Skin, Kind::Joint, Kind::Control};
    const qint64 rest = number - kParts;
    const qint64 kind = rest / 100000000;
    if (kind < 1 || kind > 4) {
      return std::nullopt;
    }
    body.kind = kinds[kind - 1];
    const auto half = static_cast<int>(rest % 100000000);
    body.mirrored = half >= 50000000;
    body.part = half % 50000000 / 100000;
    body.panel = half % 100000 / 100;
    body.place = half % 100;
    return body;
  }
  body.group = static_cast<int>(number / 1000000);
  const int half = static_cast<int>(number % 1000000);
  body.mirrored = half >= 500000;
  const int rest = half % 500000;
  if (body.group > 0) {
    body.kind = Kind::Rib;
    body.panel = rest / 1000;
    body.place = rest % 1000;
  } else {
    body.kind = Kind::Spar;
    body.spar = rest / 1000;
    body.panel = rest % 1000;
  }
  return body;
}

WingStructureInfo readWingStructureInfo(const QJsonObject& answer) {
  WingStructureInfo info;
  const auto bodyOf = [](const QJsonObject& from) {
    return static_cast<qint64>(from.value(QStringLiteral("body")).toDouble(-1.0));
  };
  for (const QJsonValue& entry : answer.value(QStringLiteral("ribs")).toArray()) {
    const QJsonObject from = entry.toObject();
    WingStructureInfo::Rib rib;
    rib.key = str(from, "key");
    rib.name = str(from, "name");
    rib.panel = str(from, "panel");
    rib.body = bodyOf(from);
    const WingRibRef place = WingRibRef::read(from);
    rib.of = place.of;
    rib.between = place.between;
    rib.share = place.share;
    rib.outline = pointsOf(from.value(QStringLiteral("outline")).toArray());
    for (const QJsonValue& hole : from.value(kLightening).toArray()) {
      const QJsonObject opening = hole.toObject();
      rib.openings.emplace_back(str(opening, "id"), pointsOf(opening.value(QStringLiteral("outline")).toArray()));
    }
    info.ribs.push_back(std::move(rib));
  }
  for (const QJsonValue& entry : answer.value(QStringLiteral("spars")).toArray()) {
    const QJsonObject from = entry.toObject();
    WingStructureInfo::Spar spar;
    spar.id = str(from, "id");
    spar.name = str(from, "name");
    for (const QJsonValue& member : from.value(QStringLiteral("members")).toArray()) {
      const QJsonObject body = member.toObject();
      spar.bodies.append(bodyOf(body));
      spar.mirrored.append(body.value(QStringLiteral("mirrored")).toBool());
      spar.axes.push_back(pointsOf(body.value(QStringLiteral("axis")).toArray()));
    }
    info.spars.push_back(std::move(spar));
  }
  for (const QString& list : {kEdges, kSkins, kJoints, kControls}) {
    for (const QJsonValue& entry : answer.value(list).toArray()) {
      const QJsonObject from = entry.toObject();
      WingStructureInfo::Part part;
      part.id = str(from, "id");
      for (const QJsonValue& one : from.value(QStringLiteral("members")).toArray()) {
        part.members.push_back(partMember(one.toObject()));
      }
      info.parts.push_back(std::move(part));
    }
  }
  for (const QJsonValue& entry : answer.value(QStringLiteral("findings")).toArray()) {
    const QJsonObject from = entry.toObject();
    WingStructureInfo::Finding finding;
    finding.kind = str(from, "kind");
    finding.message = str(from, "message");
    finding.rib = str(from, "rib");
    finding.spars = textsOf(from.value(QStringLiteral("spars")).toArray());
    finding.parts = textsOf(from.value(QStringLiteral("parts")).toArray());
    finding.places = from.value(QStringLiteral("places")).toArray();
    info.findings.push_back(std::move(finding));
  }
  for (const QJsonValue& entry : answer.value(QStringLiteral("unresolved")).toArray()) {
    const QJsonObject from = entry.toObject();
    WingStructureInfo::Unresolved lost;
    lost.rib = str(from, "rib");
    lost.excluded = from.value(QStringLiteral("excluded")).toBool();
    lost.choices = textsOf(from.value(QStringLiteral("choices")).toArray());
    info.unresolved.push_back(std::move(lost));
  }
  for (const WingStructureInfo::Finding& finding : info.findings) {
    if (finding.kind == QStringLiteral("unresolved_override")) {
      continue;
    }
    const WingStructureInfo::Rib* at = finding.rib.isEmpty() ? nullptr : info.rib({finding.rib});
    if (at != nullptr) {
      info.found.insert(at->body);
    }
    for (const WingStructureInfo::Spar& spar : info.spars) {
      if (finding.spars.contains(spar.id)) {
        info.found.unite(QSet<qint64>(spar.bodies.begin(), spar.bodies.end()));
      }
    }
    for (const WingStructureInfo::Part& part : info.parts) {
      for (const WingStructureInfo::Part::Member& member : part.members) {
        if (finding.parts.contains(part.id)) {
          info.found.insert(member.body);
        }
      }
    }
  }
  return info;
}

std::optional<QString> WingStructureInfo::keyNow(const WingRibRef& meant) const {
  const std::optional<InsideKey> inside = insideKey(meant.key);
  if (!inside || meant.of <= 0) {
    return meant.key;
  }
  // Any rib of the stretch tells how it is divided now.
  for (const Rib& one : ribs) {
    const std::optional<InsideKey> other = insideKey(one.key);
    if (!other || other->before != inside->before || one.of <= 0) {
      continue;
    }
    if (!meant.between.isEmpty() && meant.between != one.between) {
      return std::nullopt;
    }
    if (meant.of == one.of) {
      return inside->place < one.of ? std::optional<QString>(meant.key) : std::nullopt;
    }
    if (meant.between.isEmpty() || one.share <= 0.0) {
      return std::nullopt;
    }
    const double step = one.share / other->place;
    const int place = qRound(meant.share / step);
    if (place < 1 || place >= one.of || std::abs(place * step - meant.share) > kSameShare) {
      return std::nullopt;
    }
    return inside->before + QString::number(place) + inside->after;
  }
  return std::nullopt;
}

const WingStructureInfo::Rib* WingStructureInfo::rib(const WingRibRef& meant) const {
  const auto named = [this](const QString& wanted) -> const Rib* {
    const auto it = std::find_if(ribs.begin(), ribs.end(), [&wanted](const Rib& one) { return one.key == wanted; });
    return it == ribs.end() ? nullptr : &*it;
  };
  const std::optional<QString> key = keyNow(meant);
  if (!key) {
    return nullptr;
  }
  // A key of both halves is the mirrored one's when the structure has only
  // that half.
  const Rib* first = named(*key);
  return first != nullptr || key->endsWith(QStringLiteral(":m")) ? first : named(*key + QStringLiteral(":m"));
}

// ---------------------------------------------------------------------------
// The definition

WingRibRef WingRibRef::read(const QJsonValue& from) {
  if (from.isString()) {
    return {from.toString()};
  }
  const QJsonObject object = from.toObject();
  return {str(object, "rib"), object.value(QStringLiteral("of")).toInt(),
          textsOf(object.value(QStringLiteral("between")).toArray()), object.value(QStringLiteral("share")).toDouble()};
}

void WingRibRef::write(QJsonObject& into) const {
  into.insert(kRib, key);
  if (of > 0) {
    into.insert(QStringLiteral("of"), of);
  }
  if (!between.isEmpty()) {
    into.insert(QStringLiteral("between"), QJsonArray::fromStringList(between));
    into.insert(QStringLiteral("share"), share);
  }
}

QJsonValue WingRibRef::excluded() const {
  if (of <= 0) {
    return key;
  }
  QJsonObject object;
  write(object);
  return object;
}

QString WingRibRef::choice() const {
  QStringList parts{key};
  if (of > 0) {
    parts << QString::number(of);
    if (between.size() == 2) {
      parts << between << QString::number(share, 'g', 17);
    }
  }
  return parts.join(QLatin1Char('|'));
}

WingRibRef WingRibRef::fromChoice(const QString& value) {
  const QStringList parts = value.split(QLatin1Char('|'));
  WingRibRef rib{parts.value(0), parts.value(1).toInt()};
  if (parts.size() == 5) {
    rib.between = parts.mid(2, 2);
    rib.share = parts.at(4).toDouble();
  }
  return rib;
}

QStringList sparSizes(const QString& type) {
  const QString diameter = QStringLiteral("diameter");
  const QString width = QStringLiteral("width");
  const QString height = QStringLiteral("height");
  const QString wall = QStringLiteral("wall");
  static const QHash<QString, QStringList> sizes{
      {QStringLiteral("rod"), {diameter}},
      {QStringLiteral("tube"), {diameter, wall}},
      {QStringLiteral("rectangle"), {width, height}},
      {QStringLiteral("square_tube"), {width, wall}},
      {QStringLiteral("rectangular_tube"), {width, height, wall}},
      {QStringLiteral("upper_cap"), {width, kThickness}},
      {QStringLiteral("lower_cap"), {width, kThickness}},
      {QStringLiteral("web"), {kThickness, QStringLiteral("lower_margin"), QStringLiteral("upper_margin")}},
  };
  return sizes.value(type);
}

bool sparOnSurface(const QString& type) {
  return type == QStringLiteral("upper_cap") || type == QStringLiteral("lower_cap") || type == QStringLiteral("web");
}

Built WingStructurePanel::build(const CommandState& state, const WingStructurePaths& paths) const {
  Built result;
  QJsonObject def;
  const QString type = QStringLiteral("type");
  const QString zero = QStringLiteral("0 mm");

  if (state.choice(kPanelsUse) == kChosen) {
    const QJsonArray panels = chosenIn(state, kPanels, kPanel);
    if (panels.isEmpty()) {
      return Built::failure(QObject::tr("Choose at least one panel of the wing."), kPanelsUse);
    }
    def.insert(QStringLiteral("panels"), panels);
  }
  // Both halves of a wing that has them are meant without the field.
  const QStringList given = state.text(kGiven).split(QLatin1Char(' '));
  const QString sides = state.choice(kSides);
  if (given.contains(kSides) || (m_shared->source.bothHalves && sides != QStringLiteral("both"))) {
    def.insert(kSides, sides);
  }
  if (state.choice(kSourceUse) == QStringLiteral("physical")) {
    def.insert(QStringLiteral("source_use"), state.choice(kSourceUse));
  }
  QJsonObject skin;
  putUnlessPlain(skin, kUpperAllowance, state, kSkinUpper, zero);
  putUnlessPlain(skin, kLowerAllowance, state, kSkinLower, zero);
  if (!skin.isEmpty() || given.contains(QStringLiteral("skin"))) {
    def.insert(QStringLiteral("skin"), skin);
  }
  if (m_ribs->count(state) == 0 && m_spars->count(state) == 0 && !m_parts.makesBody(state)) {
    return Built::asking(QObject::tr("Add a rib group, a spar or another part of the structure."));
  }

  // The spars first: ribs refer to them.
  QSet<QString> sparIds;
  QJsonArray spars;
  for (int i = 0; i < m_spars->count(state); ++i) {
    const CommandState row = m_spars->at(state, i);
    const QString id = row.text(kSparId);
    sparIds.insert(id);
    QJsonObject spar{{QStringLiteral("id"), id}};
    if (const QString name = row.text(kSparName); !name.trimmed().isEmpty()) {
      spar.insert(QStringLiteral("name"), name);
    }
    QJsonObject section{{type, row.choice(kSparType)}};
    for (const QString& size : sparSizes(row.choice(kSparType))) {
      if (size.endsWith(QStringLiteral("_margin"))) {
        putUnlessPlain(section, size, row, kSparPrefix + size, zero);
      } else {
        section.insert(size, row.expression(kSparPrefix + size));
      }
    }
    spar.insert(QStringLiteral("section"), section);
    spar.insert(QStringLiteral("start"), sparEnd(row, kSparStart));
    spar.insert(QStringLiteral("end"), sparEnd(row, kSparEnd));
    // The middle is meant without the field. A cap or a web has no height and
    // no rotation; a zero of its own that a parameter names stays.
    const bool inside = !sparOnSurface(row.choice(kSparType));
    const auto stays = [&row, inside](const QString& key) {
      return inside || (!row.parameterName(key).isEmpty() && isZero(row.text(key)));
    };
    QJsonObject vertical;
    if (stays(kSparOffset)) {
      putUnlessPlain(vertical, QStringLiteral("offset"), row, kSparOffset, zero);
    }
    const QString reference = row.choice(kSparVertical);
    if (!vertical.isEmpty() || !row.text(kSparGiven).isEmpty() || (inside && reference != QStringLiteral("middle"))) {
      vertical.insert(QStringLiteral("reference"), reference);
      spar.insert(QStringLiteral("vertical"), vertical);
    }
    if (stays(kSparRotation)) {
      putUnlessPlain(spar, QStringLiteral("rotation_angle"), row, kSparRotation, QStringLiteral("0 deg"));
    }
    const QString pathType = row.choice(kSparPath);
    QJsonObject path{{type, pathType}};
    if (pathType == QStringLiteral("follow")) {
      for (const auto& [field, key] : {std::pair{"follow_sweep", kFollowSweep},
                                       std::pair{"follow_dihedral", kFollowDihedral},
                                       std::pair{"follow_twist", kFollowTwist}}) {
        if (!row.checked(key)) {
          path.insert(QLatin1String(field), false);
        }
      }
    } else if (pathType == QStringLiteral("custom")) {
      // The panel asks for the selected spar's own; the others' are asked
      // for here.
      const Selection curves = row.items(kSparCurves);
      if (curves.isEmpty()) {
        return Built::failure(QObject::tr("Pick the path of %1.").arg(markedSpar(row)), kSpars);
      }
      const QJsonValue stored = paths.store(curves, row.checked(kSparChain), result, kSparCurves);
      if (!result.error.isEmpty()) {
        return result;
      }
      path.insert(QStringLiteral("curves"), stored);
    }
    if (pathType != QStringLiteral("straight")) {
      spar.insert(QStringLiteral("path"), path);
    }
    putUnlessPlain(spar, kClearance, row, kSparClearance, zero);
    if (const QString cutout = row.choice(kSparCutout); cutout != QStringLiteral("hole")) {
      spar.insert(QStringLiteral("cutout"), QJsonObject{{type, cutout}});
    }
    putMaterial(spar, row, kSparMaterial);
    spars.append(spar);
  }

  // A rib square to a spar that was taken out, or to none yet.
  const auto sparMissing = [&sparIds](const QJsonObject& orientation) {
    return str(orientation, "type") == QStringLiteral("spar") && !sparIds.contains(str(orientation, "spar"));
  };

  QJsonArray ribs;
  for (int i = 0; i < m_ribs->count(state); ++i) {
    const CommandState row = m_ribs->at(state, i);
    const QString group = markedRibGroup(row);
    QJsonObject rib{{QStringLiteral("id"), row.text(kRibId)}};
    if (const QString name = row.text(kRibName); !name.trimmed().isEmpty()) {
      rib.insert(QStringLiteral("name"), name);
    }
    if (row.choice(kRibPanelsUse) == kChosen) {
      const QJsonArray panels = chosenIn(row, kRibPanels, kPanel);
      if (panels.isEmpty()) {
        return Built::failure(QObject::tr("Choose at least one panel for %1.").arg(group), kRibs);
      }
      rib.insert(QStringLiteral("panels"), panels);
    }
    const QString divided = row.choice(kRibDistribution);
    QJsonObject distribution{{type, divided}};
    if (divided == QStringLiteral("count")) {
      distribution.insert(QStringLiteral("count"), row.expression(kRibCount));
    } else if (divided == QStringLiteral("positions")) {
      const QJsonArray places = placesOf(row, kRibPositions, false);
      if (places.isEmpty()) {
        return Built::failure(QObject::tr("Add at least one place for the ribs of %1.").arg(group), kRibs);
      }
      distribution.insert(QStringLiteral("positions"), places);
    } else {
      distribution.insert(QStringLiteral("spacing"), row.expression(kRibSpacing));
    }
    rib.insert(QStringLiteral("distribution"), distribution);
    for (const auto& [field, key] :
         {std::pair{"root_rib", kRibRoot}, std::pair{"tip_rib", kRibTip}, std::pair{"boundary_ribs", kRibBoundary}}) {
      if (!row.checked(key)) {
        rib.insert(QLatin1String(field), false);
      }
    }
    if (const QJsonArray doubled = chosenIn(row, kRibDoubled, kBoundary); !doubled.isEmpty()) {
      rib.insert(QStringLiteral("doubled"), doubled);
      putUnlessPlain(rib, QStringLiteral("double_gap"), row, kRibDoubleGap, zero);
    } else if (!row.parameterName(kRibDoubleGap).isEmpty()) {
      // Not shown and without effect, but a parameter others may use.
      rib.insert(QStringLiteral("double_gap"), row.expression(kRibDoubleGap));
    }
    putUnlessPlain(rib, QStringLiteral("start_offset"), row, kRibStartOffset, zero);
    putUnlessPlain(rib, QStringLiteral("end_offset"), row, kRibEndOffset, zero);
    QJsonArray exclude;
    for (const QJsonValue& value : chosenIn(row, kRibExclude, kRib)) {
      exclude.append(WingRibRef::fromChoice(value.toString()).excluded());
    }
    if (!exclude.isEmpty()) {
      rib.insert(QStringLiteral("exclude"), exclude);
    }
    if (const QJsonArray extra = placesOf(row, kRibExtra, true); !extra.isEmpty()) {
      rib.insert(QStringLiteral("extra"), extra);
    }
    rib.insert(kThickness, row.expression(kRibThickness));
    putMaterial(rib, row, kRibMaterial);
    if (const QJsonObject orientation = orientationOf(row, kRibPrefix);
        str(orientation, "type") != QStringLiteral("root")) {
      if (sparMissing(orientation)) {
        return Built::failure(QObject::tr("Choose the spar that %1 is square to.").arg(group), kRibs);
      }
      rib.insert(kOrientation, orientation);
    }
    putUnlessPlain(rib, kChordStart, row, kRibPrefix + kChordStart, QStringLiteral("0 %"));
    putUnlessPlain(rib, kChordEnd, row, kRibPrefix + kChordEnd, QStringLiteral("100 %"));
    for (const QString& field : shapeLengths()) {
      putUnlessPlain(rib, field, row, kRibPrefix + field, zero);
    }
    putGiven(rib, kUpperAllowance, row, kRibPrefix + kUpperAllowance);
    putGiven(rib, kLowerAllowance, row, kRibPrefix + kLowerAllowance);
    if (const QString mode = row.choice(kRibPrefix + kMode); mode != QStringLiteral("flat")) {
      rib.insert(kMode, mode);
    }
    // Along the chord is meant without the field.
    if (const QString grain = row.choice(kRibGrain); !grain.isEmpty() && grain != QStringLiteral("chord")) {
      rib.insert(kGrain, grain);
    }
    ribs.append(rib);
  }
  if (!ribs.isEmpty()) {
    def.insert(QStringLiteral("ribs"), ribs);
  }

  QJsonArray overrides;
  QStringList overridden;
  for (int i = 0; i < m_overrides->count(state); ++i) {
    const CommandState row = m_overrides->at(state, i);
    const WingRibRef meant = WingRibRef::fromChoice(row.choice(kOwnRib));
    if (meant.key.isEmpty()) {
      return Built::failure(QObject::tr("Choose the rib that has values of its own."), kOverrides);
    }
    // The same rib when they mean the same one now; two whose ribs are not
    // there only when they say the same of it.
    const QString now = m_shared->info.keyNow(meant).value_or(meant.choice());
    if (overridden.contains(now)) {
      return Built::failure(QObject::tr("Two entries under Single ribs are about the same rib. Remove one of them."),
                            kOverrides);
    }
    overridden << now;
    QJsonObject own;
    meant.write(own);
    putGiven(own, kThickness, row, kOwnPrefix + kThickness);
    putMaterial(own, row, kOwnPrefix + kMaterial);
    if (const QJsonObject orientation = orientationOf(row, kOwnPrefix); !orientation.isEmpty()) {
      if (sparMissing(orientation)) {
        return Built::failure(QObject::tr("Choose the spar that the single rib is square to."), kOverrides);
      }
      own.insert(kOrientation, orientation);
    }
    const QStringList fields =
        QStringList{kChordStart, kChordEnd} + shapeLengths() + QStringList{kUpperAllowance, kLowerAllowance};
    for (const QString& field : fields) {
      putGiven(own, field, row, kOwnPrefix + field);
    }
    if (const QString mode = row.choice(kOwnPrefix + kMode); !mode.isEmpty() && mode != kInherited) {
      own.insert(kMode, mode);
    }
    QJsonArray cutouts;
    QStringList cut;
    for (int k = 0; k < row.rows(kOwnCutouts); ++k) {
      const CommandState cutout = row.row(kOwnCutouts, k);
      const QString spar = cutout.choice(kSpar);
      if (spar.isEmpty()) {
        return Built::failure(QObject::tr("Choose the spar of each cutout of the single rib."), kOverrides);
      }
      if (cut.contains(spar)) {
        return Built::failure(QObject::tr("The single rib has two cutouts for the same spar. Remove one of them."),
                              kOverrides);
      }
      cut << spar;
      QJsonObject entry{{kSpar, spar}};
      if (const QString kind = cutout.choice(kCutout); !kind.isEmpty() && kind != kInherited) {
        entry.insert(type, kind);
      }
      putGiven(entry, kClearance, cutout, kClearance);
      cutouts.append(entry);
    }
    if (!cutouts.isEmpty()) {
      own.insert(QStringLiteral("cutouts"), cutouts);
    }
    if (!m_parts.buildOwnOpenings(row, own, result)) {
      return result;
    }
    overrides.append(own);
  }
  if (!overrides.isEmpty()) {
    def.insert(QStringLiteral("overrides"), overrides);
  }
  if (!spars.isEmpty()) {
    def.insert(QStringLiteral("spars"), spars);
  }
  if (!m_parts.build(state, paths, sparIds, def, result)) {
    return result;
  }
  putUnlessPlain(def, kMinimumMaterial, state, kMinimumMaterial, QStringLiteral("2 mm"));
  if (const QString output = state.choice(kOutput); output != QStringLiteral("bodies")) {
    def.insert(QStringLiteral("output"), output);
  }
  result.def = def;
  return result;
}

bool WingStructurePanel::showable(const QJsonObject& feature, const WingStructurePaths& paths) {
  for (const QJsonValue& entry : feature.value(QStringLiteral("spars")).toArray()) {
    const QJsonObject path = entry.toObject().value(QStringLiteral("path")).toObject();
    if (str(path, "type") == QStringLiteral("custom") && !paths.load(path.value(QStringLiteral("curves")), nullptr)) {
      return false;
    }
  }
  return true;
}

void WingStructurePanel::load(const QJsonObject& feature, CommandState& state, const CommandContext& context,
                              const WingStructurePaths& paths) const {
  const QString uid = str(feature, "uid");
  state.setText(kFeature, uid);
  // `without`: what the model takes when the definition leaves it out.
  const auto length = [&](const QString& key, const QJsonValue& slot, const QString& without = QStringLiteral("0 mm")) {
    state.setText(key, without);
    loadSlot(state, key, slot, uid, context);
  };
  const auto ratio = [&](const QString& key, const QJsonValue& slot, const QString& without) {
    state.setText(key, without);
    if (!slot.isUndefined() && !slot.isNull()) {
      loadRatio(state, key, slot, uid, context);
    }
  };
  const auto material = [&](const QString& key, const QJsonObject& from, const QString& without) {
    const QString id = str(from, "material");
    state.setChoice(key, id.isEmpty() ? without : id);
  };
  const auto choice = [&](const QString& key, const QJsonValue& value, const QString& without) {
    state.setChoice(key, value.toString(without));
  };

  const QJsonArray panels = feature.value(QStringLiteral("panels")).toArray();
  state.setChoice(kPanelsUse, panels.isEmpty() ? kAll : kChosen);
  loadChosen(state, kPanels, kPanel, panels);
  choice(kSides, feature.value(kSides), QStringLiteral("both"));
  QStringList given;
  for (const QString& field : {kSides, QStringLiteral("skin")}) {
    if (feature.contains(field)) {
      given << field;
    }
  }
  state.setText(kGiven, given.join(QLatin1Char(' ')));
  choice(kSourceUse, feature.value(QStringLiteral("source_use")), QStringLiteral("reference"));
  const QJsonObject skin = feature.value(QStringLiteral("skin")).toObject();
  length(kSkinUpper, skin.value(kUpperAllowance));
  length(kSkinLower, skin.value(kLowerAllowance));
  length(kMinimumMaterial, feature.value(kMinimumMaterial), QStringLiteral("2 mm"));
  choice(kOutput, feature.value(QStringLiteral("output")), QStringLiteral("bodies"));

  m_spars->clear(state);
  for (const QJsonValue& entry : feature.value(QStringLiteral("spars")).toArray()) {
    const QJsonObject spar = entry.toObject();
    m_spars->add(state, m_spars->count(state));
    state.setText(kSparId, str(spar, "id"));
    state.setText(kSparName, str(spar, "name"));
    const QJsonObject section = spar.value(QStringLiteral("section")).toObject();
    state.setChoice(kSparType, str(section, "type"));
    for (const QString& size : sparSizes(str(section, "type"))) {
      length(kSparPrefix + size, section.value(size));
    }
    loadSparEnd(state, kSparStart, spar.value(QStringLiteral("start")).toObject(), uid, context);
    loadSparEnd(state, kSparEnd, spar.value(QStringLiteral("end")).toObject(), uid, context);
    const QJsonObject vertical = spar.value(QStringLiteral("vertical")).toObject();
    choice(kSparVertical, vertical.value(QStringLiteral("reference")), QStringLiteral("middle"));
    length(kSparOffset, vertical.value(QStringLiteral("offset")));
    state.setText(kSparGiven, spar.contains(QStringLiteral("vertical")) ? QStringLiteral("1") : QString());
    length(kSparRotation, spar.value(QStringLiteral("rotation_angle")), QStringLiteral("0 deg"));
    const QJsonObject path = spar.value(QStringLiteral("path")).toObject();
    choice(kSparPath, path.value(QStringLiteral("type")), QStringLiteral("straight"));
    state.setChecked(kFollowSweep, path.value(QStringLiteral("follow_sweep")).toBool(true));
    state.setChecked(kFollowDihedral, path.value(QStringLiteral("follow_dihedral")).toBool(true));
    state.setChecked(kFollowTwist, path.value(QStringLiteral("follow_twist")).toBool(true));
    if (path.contains(QStringLiteral("curves"))) {
      bool chain = false;
      state.setItems(kSparCurves, paths.load(path.value(QStringLiteral("curves")), &chain).value_or(Selection{}));
      state.setChecked(kSparChain, chain);
    }
    length(kSparClearance, spar.value(kClearance));
    choice(kSparCutout, spar.value(QStringLiteral("cutout")).toObject().value(QStringLiteral("type")),
           QStringLiteral("hole"));
    material(kSparMaterial, spar, kNoMaterial);
  }
  m_spars->choose(state, 0);

  m_ribs->clear(state);
  for (const QJsonValue& entry : feature.value(QStringLiteral("ribs")).toArray()) {
    const QJsonObject rib = entry.toObject();
    m_ribs->add(state, m_ribs->count(state));
    state.setText(kRibId, str(rib, "id"));
    state.setText(kRibName, str(rib, "name"));
    const QJsonArray own = rib.value(QStringLiteral("panels")).toArray();
    state.setChoice(kRibPanelsUse, own.isEmpty() ? kAll : kChosen);
    loadChosen(state, kRibPanels, kPanel, own);
    const QJsonObject distribution = rib.value(QStringLiteral("distribution")).toObject();
    state.setChoice(kRibDistribution, str(distribution, "type"));
    loadSlot(state, kRibSpacing, distribution.value(QStringLiteral("spacing")), uid, context);
    loadSlot(state, kRibCount, distribution.value(QStringLiteral("count")), uid, context);
    loadPlaces(state, kRibPositions, distribution.value(QStringLiteral("positions")).toArray(), uid, context);
    loadPlaces(state, kRibExtra, rib.value(QStringLiteral("extra")).toArray(), uid, context);
    state.setChecked(kRibRoot, rib.value(QStringLiteral("root_rib")).toBool(true));
    state.setChecked(kRibTip, rib.value(QStringLiteral("tip_rib")).toBool(true));
    state.setChecked(kRibBoundary, rib.value(QStringLiteral("boundary_ribs")).toBool(true));
    loadChosen(state, kRibDoubled, kBoundary, rib.value(QStringLiteral("doubled")).toArray());
    length(kRibDoubleGap, rib.value(QStringLiteral("double_gap")));
    length(kRibStartOffset, rib.value(QStringLiteral("start_offset")));
    length(kRibEndOffset, rib.value(QStringLiteral("end_offset")));
    QJsonArray exclude;
    for (const QJsonValue& value : rib.value(QStringLiteral("exclude")).toArray()) {
      exclude.append(WingRibRef::read(value).choice());
    }
    loadChosen(state, kRibExclude, kRib, exclude);
    loadSlot(state, kRibThickness, rib.value(kThickness), uid, context);
    material(kRibMaterial, rib, kNoMaterial);
    state.setChoice(kRibPrefix + kOrientation, QStringLiteral("root"));
    loadOrientation(state, kRibPrefix, rib.value(kOrientation).toObject(), uid, context);
    ratio(kRibPrefix + kChordStart, rib.value(kChordStart), QStringLiteral("0 %"));
    ratio(kRibPrefix + kChordEnd, rib.value(kChordEnd), QStringLiteral("100 %"));
    for (const QString& field : shapeLengths()) {
      length(kRibPrefix + field, rib.value(field));
    }
    length(kRibPrefix + kUpperAllowance, rib.value(kUpperAllowance), QString());
    length(kRibPrefix + kLowerAllowance, rib.value(kLowerAllowance), QString());
    choice(kRibPrefix + kMode, rib.value(kMode), QStringLiteral("flat"));
    choice(kRibGrain, rib.value(kGrain), QStringLiteral("chord"));
  }
  m_ribs->choose(state, 0);

  m_overrides->clear(state);
  for (const QJsonValue& entry : feature.value(QStringLiteral("overrides")).toArray()) {
    const QJsonObject own = entry.toObject();
    m_overrides->add(state, m_overrides->count(state));
    state.setChoice(kOwnRib, WingRibRef::read(own).choice());
    length(kOwnPrefix + kThickness, own.value(kThickness), QString());
    material(kOwnPrefix + kMaterial, own, kInherited);
    state.setChoice(kOwnPrefix + kOrientation, kInherited);
    loadOrientation(state, kOwnPrefix, own.value(kOrientation).toObject(), uid, context);
    ratio(kOwnPrefix + kChordStart, own.value(kChordStart), QString());
    ratio(kOwnPrefix + kChordEnd, own.value(kChordEnd), QString());
    const QStringList fields = shapeLengths() + QStringList{kUpperAllowance, kLowerAllowance};
    for (const QString& field : fields) {
      length(kOwnPrefix + field, own.value(field), QString());
    }
    choice(kOwnPrefix + kMode, own.value(kMode), kInherited);
    const QJsonArray cutouts = own.value(QStringLiteral("cutouts")).toArray();
    state.setRows(kOwnCutouts, static_cast<int>(cutouts.size()));
    for (int k = 0; k < cutouts.size(); ++k) {
      const QJsonObject cutout = cutouts.at(k).toObject();
      const auto key = [k](const QString& id) { return CommandState::rowKey(kOwnCutouts, k, id); };
      state.setChoice(key(kSpar), str(cutout, "spar"));
      choice(key(kCutout), cutout.value(QStringLiteral("type")), kInherited);
      length(key(kClearance), cutout.value(kClearance), QString());
    }
    WingStructureParts::loadOwnOpenings(own, state, uid, context);
  }
  m_overrides->choose(state, 0);
  m_parts.load(feature, state, context);
  // The group shown is highlighted, else the spar, else the first other part.
  QString list = m_ribs->count(state) > 0 ? kRibs : kSpars;
  for (const QString& other : WingStructureParts::lists()) {
    if (state.rows(list) == 0 && state.rows(other) > 0) {
      list = other;
    }
  }
  state.setText(kMarked, rowMark(state, list));
  state.setText(kMarkedList, list);
}

} // namespace mitcad::cmd
