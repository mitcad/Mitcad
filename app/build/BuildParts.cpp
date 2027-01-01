// SPDX-License-Identifier: MIT
// The BUILD parts of the design and which of them an item of the view belongs
// to (BuildModel.hpp, "BUILD parts"): in a file of its own, without the
// commands' helpers, so that the unit test build_part_finder links it.
#include "BuildModel.hpp"

#include <cmath>
#include <exception>
#include <limits>
#include <utility>

namespace mitcad::build {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// A rotation about a part's axis (radians, as the replies give angles) in
// quarter turns, 0 to 3.
int quarterTurns(const QJsonValue& value) {
  const double radians = value.toDouble();
  if (!value.isDouble() || !std::isfinite(radians)) {
    return 0;
  }
  const long turns = std::lround(radians / (3.14159265358979323846 / 2.0));
  return static_cast<int>(((turns % 4) + 4) % 4);
}

BuildPart buildPartOf(const QJsonObject& entry) {
  BuildPart part;
  part.raw = entry;
  part.component = text(entry, "component");
  part.name = text(entry, "name");
  part.role = text(entry, "role");
  part.source = text(entry, "source");
  part.designation = text(entry, "designation");
  part.supplier = text(entry, "supplier");
  part.partNumber = text(entry, "part_number");
  part.config = text(entry, "config");
  part.addedBy = text(entry, "added_by");
  part.length = lengthOf(entry.value(QStringLiteral("length")));
  part.ends = entry.value(QStringLiteral("ends")).toObject();
  part.bound = entry.value(QStringLiteral("bound")).toObject();
  part.adds = entry.value(QStringLiteral("adds")).toArray();
  part.machining = entry.value(QStringLiteral("machining")).toArray();
  part.flip = entry.value(QStringLiteral("flip")).toBool();
  part.rotate = quarterTurns(entry.value(QStringLiteral("rotate"))) * 90;
  part.kind = text(entry, "kind");
  part.grade = text(entry, "grade");
  part.set = text(entry, "set");
  part.spacing = entry.value(QStringLiteral("spacing")).toObject();
  return part;
}

} // namespace

QVector<BuildPart> buildParts(const CommandContext& context) {
  try {
    return buildPartsOf(context.queryObject({{QStringLiteral("query"), QStringLiteral("build_parts")}})
                            .value(QStringLiteral("parts"))
                            .toArray());
  } catch (const std::exception&) {
    return {}; // none the model can tell
  }
}

QVector<BuildPart> buildPartsOf(const QJsonArray& entries) {
  QVector<BuildPart> parts;
  parts.reserve(entries.size());
  for (const QJsonValue& value : entries) {
    parts.append(buildPartOf(value.toObject()));
  }
  return parts;
}

bool hasBuildParts(const CommandContext& context) { return !buildParts(context).isEmpty(); }

std::optional<BuildPart> PartFinder::partOf(const SelectionItem& item) {
  if (!m_parts) {
    m_parts = buildParts(m_context);
    for (const BuildPart& part : std::as_const(*m_parts)) {
      m_components.insert(part.component);
    }
  }
  // The innermost BUILD component on the item's path: a part's own
  // features may put its bodies in it, never deeper.
  QString component = m_occurrences.innermost(item.occurrence, m_components);
  if (component.isEmpty() && item.kind == SelectKind::Component) {
    component = item.owner;
  }
  if (component.isEmpty() || !m_components.contains(component)) {
    return std::nullopt;
  }
  for (const BuildPart& part : std::as_const(*m_parts)) {
    if (part.component == component) {
      return part;
    }
  }
  return std::nullopt;
}

std::optional<BuildPart> partOf(const SelectionItem& item, const CommandContext& context) {
  return PartFinder(context).partOf(item);
}

QVector<BuildPart> partsOf(const Selection& items, const CommandContext& context) {
  QVector<BuildPart> parts;
  PartFinder finder(context);
  for (const SelectionItem& item : items) {
    const std::optional<BuildPart> part = finder.partOf(item);
    if (!part) {
      continue;
    }
    bool known = false;
    for (const BuildPart& other : parts) {
      known = known || other.component == part->component;
    }
    if (!known) {
      parts.append(*part);
    }
  }
  return parts;
}

double lengthOf(const QJsonValue& value) {
  // Millimetres: a number, or build_preview's {"value", "target", "mode"}.
  if (value.isDouble()) {
    return value.toDouble();
  }
  const QJsonValue number = value.toObject().value(QStringLiteral("value"));
  return number.isDouble() ? number.toDouble() : std::numeric_limits<double>::quiet_NaN();
}

} // namespace mitcad::build
