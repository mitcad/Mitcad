// SPDX-License-Identifier: MIT
#include "Connections.hpp"

#include <algorithm>
#include <optional>
#include <utility>

#include <QHash>
#include <QObject>
#include <QStringList>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "BuildCatalog.hpp"
#include "CutListTables.hpp"

namespace mitcad::build {

const QString kNoConnection = QStringLiteral("none");

namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// One system without its grid: "B8" of "B8/30" or of {type, slot, grid}.
QString systemOf(const QJsonValue& system) {
  if (system.isString()) {
    return system.toString().section(QLatin1Char('/'), 0, 0);
  }
  const QJsonObject block = system.toObject();
  const int slot = block.value(QStringLiteral("slot")).toInt();
  return text(block, "type") + (slot > 0 ? QString::number(slot) : QString());
}

std::optional<gp_Vec> vectorOf(const QJsonValue& value) {
  const QJsonArray numbers = value.toArray();
  if (numbers.size() < 3) {
    return std::nullopt;
  }
  return gp_Vec(numbers[0].toDouble(), numbers[1].toDouble(), numbers[2].toDouble());
}

} // namespace

QString systemsOf(const QJsonObject& meeting) {
  QStringList systems;
  for (const QJsonValue& value : meeting.value(QStringLiteral("systems")).toArray()) {
    const QString system = systemOf(value);
    if (system.isEmpty()) {
      return {};
    }
    systems << system;
  }
  systems.sort();
  systems.removeDuplicates();
  return systems.join(QLatin1Char(' '));
}

QJsonObject meetingOf(const Part& profile) {
  const QJsonValue system = profile.build.value(QStringLiteral("system"));
  if (!system.isObject()) {
    return {};
  }
  QJsonArray bores;
  for (const QJsonValue& value : profile.build.value(QStringLiteral("frames")).toArray()) {
    const QJsonObject frame = value.toObject();
    if (text(frame, "kind") == QStringLiteral("bore")) {
      const double diameter = millimetres(frame.value(QStringLiteral("diameter")));
      bores.append(diameter > 0.0 ? QJsonValue(diameter) : QJsonValue());
    }
  }
  const QJsonObject side{{QStringLiteral("part"), profile.component}, {QStringLiteral("bores"), bores}};
  return {{QStringLiteral("systems"), QJsonArray{system, system}},
          {QStringLiteral("a"), side},
          {QStringLiteral("b"), side}};
}

const Part* connectionNow(const QVector<Part>& candidates, const QJsonObject& junction) {
  const QJsonObject now = junction.value(QStringLiteral("connection")).toObject();
  if (now.isEmpty()) {
    return nullptr;
  }
  const bool component = now.value(QStringLiteral("connector")).toBool();
  const auto found = std::find_if(candidates.cbegin(), candidates.cend(), [&](const Part& part) {
    return part.connection != component && part.library == text(now, "library") && part.component == text(now, "id");
  });
  return found == candidates.cend() ? nullptr : &*found;
}

QString connectionText(const QJsonObject& connection, const LengthFormat& units) {
  const QJsonArray holes = connection.value(QStringLiteral("holes")).toArray();
  QStringList parts;
  QHash<QString, int> counts;
  for (const QJsonValue& value : connection.value(QStringLiteral("parts")).toArray()) {
    const QString name = text(value.toObject(), "name");
    if (counts[name]++ == 0) {
      parts << name;
    }
  }
  QStringList shown;
  for (const QString& name : std::as_const(parts)) {
    shown << (counts.value(name) > 1 ? QStringLiteral("%1 × %2").arg(counts.value(name)).arg(name) : name);
  }
  QStringList sizes;
  for (const QJsonValue& hole : holes) {
    const QString size = holeText(hole.toObject(), units);
    if (!sizes.contains(size)) {
      sizes << size;
    }
  }
  QStringList about;
  if (!shown.isEmpty()) {
    about << shown.join(QStringLiteral(", "));
  }
  if (!holes.isEmpty()) {
    about << QObject::tr("%n hole(s) in the profiles: %1", nullptr, static_cast<int>(holes.size()))
                 .arg(sizes.join(QStringLiteral("; ")));
  }
  return about.join(QStringLiteral("; "));
}

QJsonArray connectionNotices(const QJsonObject& connection) {
  QJsonArray notices = connection.value(QStringLiteral("notices")).toArray();
  QStringList said;
  for (const QJsonValue& notice : std::as_const(notices)) {
    said << text(notice.toObject(), "message");
  }
  for (const QJsonValue& warning : connection.value(QStringLiteral("warnings")).toArray()) {
    if (!said.contains(warning.toString())) {
      said << warning.toString();
      notices.append(QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")},
                                 {QStringLiteral("message"), warning.toString()},
                                 {QStringLiteral("places"), QJsonArray()}});
    }
  }
  return notices;
}

TopoDS_Shape holeOutlines(const QJsonArray& holes) {
  try {
    BRep_Builder builder;
    TopoDS_Compound outlines;
    builder.MakeCompound(outlines);
    bool any = false;
    for (const QJsonValue& value : holes) {
      const QJsonObject hole = value.toObject();
      const std::optional<gp_Vec> at = vectorOf(hole.value(QStringLiteral("at")));
      const std::optional<gp_Vec> into = vectorOf(hole.value(QStringLiteral("direction")));
      const double radius = hole.value(QStringLiteral("diameter")).toDouble() / 2.0;
      if (!at || !into || into->Magnitude() < 1e-9 || radius <= 0.0) {
        continue;
      }
      const gp_Pnt mouth(at->XYZ());
      const gp_Ax2 axes(mouth, gp_Dir(*into));
      builder.Add(outlines, BRepBuilderAPI_MakeEdge(gp_Circ(axes, radius)).Edge());
      any = true;
      const double depth = hole.value(QStringLiteral("depth")).toDouble();
      if (depth <= 0.0) {
        continue; // through: its mouth alone
      }
      const gp_Vec down = gp_Vec(axes.Direction()) * depth;
      builder.Add(outlines, BRepBuilderAPI_MakeEdge(gp_Circ(axes.Translated(down), radius)).Edge());
      for (const gp_Dir& side : {axes.XDirection(), axes.YDirection(), axes.XDirection().Reversed(),
                                 axes.YDirection().Reversed()}) {
        const gp_Pnt start = mouth.Translated(gp_Vec(side) * radius);
        builder.Add(outlines, BRepBuilderAPI_MakeEdge(start, start.Translated(down)).Edge());
      }
    }
    return any ? TopoDS_Shape(outlines) : TopoDS_Shape();
  } catch (...) {
    return TopoDS_Shape(); // OCCT's Standard_Failure: no outlines then
  }
}

} // namespace mitcad::build
