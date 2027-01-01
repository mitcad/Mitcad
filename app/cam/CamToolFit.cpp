// SPDX-License-Identifier: MIT
#include "CamToolFit.hpp"

#include <QJsonValue>
#include <QSet>
#include <QtNumeric>

#include <algorithm>
#include <vector>

namespace mitcad::cam {

namespace {

QString kindOf(const QJsonObject& tool) {
  return tool.value(QStringLiteral("shape")).toObject().value(QStringLiteral("kind")).toString();
}

int numberOf(const QJsonObject& tool) { return tool.value(QStringLiteral("number")).toInt(); }

QString numberText(const QJsonObject& tool) { return QString::number(numberOf(tool)); }

} // namespace

Cutters cuttersOf(const QString& type, const QString& side) {
  if (type == QStringLiteral("drill")) {
    return Cutters::Any;
  }
  if (type == QStringLiteral("raster_finish") || type == QStringLiteral("waterline_finish") ||
      type == QStringLiteral("round_finish")) {
    return Cutters::Surfacing;
  }
  if (type == QStringLiteral("slope_finish")) {
    return Cutters::Finishing;
  }
  if (type == QStringLiteral("roughing_3d")) {
    return Cutters::Roughing;
  }
  if (type == QStringLiteral("contour") && side == QStringLiteral("on")) {
    return Cutters::EndMillOrVBit;
  }
  if (type == QStringLiteral("chamfer_2d")) {
    return Cutters::VBit;
  }
  if (type == QStringLiteral("v_carve")) {
    return Cutters::Engraver;
  }
  if (type == QStringLiteral("v_carve_clearance")) {
    return Cutters::FlatEndMill;
  }
  // An Inlay's by its walls (mitcad#8015).
  if (type == QStringLiteral("inlay")) {
    return side == QStringLiteral("straight") ? Cutters::FlatEndMill : Cutters::Engraver;
  }
  if (type == QStringLiteral("trace")) {
    return Cutters::Tracing;
  }
  if (type == QStringLiteral("texture")) {
    return Cutters::Texturing;
  }
  if (type == QStringLiteral("deburr")) {
    return Cutters::Deburring;
  }
  if (type == QStringLiteral("thread_mill")) {
    return Cutters::ThreadMill;
  }
  if (type == QStringLiteral("facing")) {
    return Cutters::Facing;
  }
  // Contour beside the outlines, Pocket, Adaptive Clearing, Rest
  // Machining, Helical Bore and Horizontal Finishing: check_mill.
  return Cutters::EndMill;
}

bool isVBit(const QJsonObject& tool) {
  const QString kind = kindOf(tool);
  return kind == QStringLiteral("engraver") || kind == QStringLiteral("chamfer") || kind == QStringLiteral("countersink");
}

namespace {

bool isTaperedBall(const QJsonObject& tool) {
  return kindOf(tool) == QStringLiteral("tapered") &&
         tool.value(QStringLiteral("shape")).toObject().value(QStringLiteral("tip")).toString() == QStringLiteral("ball");
}

} // namespace

bool toolFits(const QJsonObject& tool, Cutters cutters) {
  const QString kind = kindOf(tool);
  const bool endMill = kind == QStringLiteral("flat") || kind == QStringLiteral("bull");
  switch (cutters) {
  case Cutters::Any:
    return true;
  case Cutters::EndMill:
    return endMill;
  case Cutters::Facing:
    return endMill || kind == QStringLiteral("face_mill");
  case Cutters::EndMillOrVBit:
    return endMill || isVBit(tool);
  case Cutters::Finishing:
    return endMill || kind == QStringLiteral("ball");
  case Cutters::Surfacing:
    return toolFits(tool, Cutters::Finishing) || isTaperedBall(tool);
  case Cutters::Roughing:
    return endMill || isTaperedBall(tool);
  case Cutters::VBit:
    return isVBit(tool);
  case Cutters::Deburring:
    // (The last two break the edges underneath, from below.)
    return isVBit(tool) || kind == QStringLiteral("ball") || kind == QStringLiteral("lollipop") ||
           kind == QStringLiteral("dovetail_mill");
  case Cutters::Engraver:
    return kind == QStringLiteral("engraver") || kind == QStringLiteral("chamfer");
  case Cutters::FlatEndMill:
    return kind == QStringLiteral("flat");
  case Cutters::ThreadMill:
    return kind == QStringLiteral("thread_mill");
  case Cutters::Tracing:
    return toolFits(tool, Cutters::Finishing) || toolFits(tool, Cutters::Engraver);
  case Cutters::Texturing:
    return kind == QStringLiteral("ball") || toolFits(tool, Cutters::Engraver);
  }
  return false;
}

QJsonObject toolOf(const QJsonArray& tools, int number) {
  for (const QJsonValue& value : tools) {
    if (numberOf(value.toObject()) == number) {
      return value.toObject();
    }
  }
  return {};
}

QJsonArray offeredTools(const QJsonArray& tools, Cutters cutters, int current) {
  QJsonArray offered;
  for (const QJsonValue& value : tools) {
    const QJsonObject tool = value.toObject();
    if (toolFits(tool, cutters) || numberOf(tool) == current) {
      offered.append(tool);
    }
  }
  return offered;
}

QString defaultTool(const QJsonArray& tools, const QString& type, const QString& side) {
  const Cutters cutters = cuttersOf(type, side);
  if (cutters == Cutters::Any) {
    for (const QJsonValue& value : tools) {
      if (kindOf(value.toObject()) == QStringLiteral("drill")) {
        return numberText(value.toObject());
      }
    }
    return tools.isEmpty() ? QString() : numberText(tools.first().toObject());
  }
  if (cutters == Cutters::Finishing || cutters == Cutters::Surfacing || cutters == Cutters::Texturing) {
    for (const QJsonValue& value : tools) {
      if (kindOf(value.toObject()) == QStringLiteral("ball")) {
        return numberText(value.toObject());
      }
    }
  }
  // A 2D Chamfer and a Deburr: a chamfer mill first; a V-Carve and a Trace:
  // an engraving cutter first.
  const bool edges = cutters == Cutters::VBit || cutters == Cutters::Deburring;
  if (edges || cutters == Cutters::Engraver || cutters == Cutters::Tracing) {
    const QString first = edges ? QStringLiteral("chamfer") : QStringLiteral("engraver");
    for (const QJsonValue& value : tools) {
      if (kindOf(value.toObject()) == first) {
        return numberText(value.toObject());
      }
    }
  } else if (cutters != Cutters::FlatEndMill && cutters != Cutters::ThreadMill) {
    // An end mill first, where the operation takes one; on the line an
    // engraving cutter or a chamfer mill when the machine has no end mill.
    // (A V-Carve Clearance: the first flat end mill, below. A Texture
    // without a ball: its V-bit, below.)
    for (const QJsonValue& value : tools) {
      if (toolFits(value.toObject(), Cutters::EndMill) && toolFits(value.toObject(), cutters)) {
        return numberText(value.toObject());
      }
    }
  }
  for (const QJsonValue& value : tools) {
    if (toolFits(value.toObject(), cutters)) {
      return numberText(value.toObject());
    }
  }
  return QString();
}

bool cutsBefore(const QJsonObject& bigger, const QJsonObject& cutter) {
  if (bigger.isEmpty() || cutter.isEmpty()) {
    return false;
  }
  const double big = bigger.value(QStringLiteral("diameter")).toDouble(qQNaN());
  const double own = cutter.value(QStringLiteral("diameter")).toDouble(qQNaN());
  // As the engine: `previous_diameter > tool.diameter + 1e-9`.
  return qIsFinite(big) && qIsFinite(own) && big > own + 1e-9;
}

QJsonArray biggerTools(const QJsonArray& tools, int cutter, int current) {
  const QJsonObject cut = toolOf(tools, cutter);
  QJsonArray offered;
  for (const QJsonValue& value : tools) {
    const QJsonObject tool = value.toObject();
    if (cutsBefore(tool, cut) || numberOf(tool) == current) {
      offered.append(tool);
    }
  }
  return offered;
}

// V-Carve Clearance (mitcad#5844).

namespace {

double diameterOf(const QJsonArray& tools, int number) {
  return toolOf(tools, number).value(QStringLiteral("diameter")).toDouble(0.0);
}

int idOf(const QJsonObject& op) { return op.value(QStringLiteral("id")).toInt(); }

} // namespace

QJsonArray clearanceMills(const QJsonArray& tools) {
  std::vector<QJsonObject> mills;
  for (const QJsonValue& value : tools) {
    if (toolFits(value.toObject(), Cutters::FlatEndMill)) {
      mills.push_back(value.toObject());
    }
  }
  std::stable_sort(mills.begin(), mills.end(), [](const QJsonObject& a, const QJsonObject& b) {
    return a.value(QStringLiteral("diameter")).toDouble(0.0) > b.value(QStringLiteral("diameter")).toDouble(0.0);
  });
  QJsonArray out;
  for (const QJsonObject& mill : mills) {
    out.append(mill);
  }
  return out;
}

bool clearsFor(const QJsonObject& op, int carve) {
  const QJsonObject kind = op.value(QStringLiteral("kind")).toObject();
  return kind.value(QStringLiteral("type")).toString() == QStringLiteral("v_carve_clearance") &&
         kind.value(QStringLiteral("v_carve")).toInt() == carve && carve != 0;
}

int clearanceIndex(const QJsonArray& operations, int carve, double diameter, const QJsonArray& tools) {
  for (int i = 0; i < operations.size(); ++i) {
    const QJsonObject op = operations.at(i).toObject();
    if (idOf(op) == carve) {
      return i;
    }
    if (clearsFor(op, carve) &&
        diameterOf(tools, op.value(QStringLiteral("tool")).toInt()) < diameter - 1e-9) {
      return i;
    }
  }
  return -1;
}

ClearancePlan clearancePlan(const QJsonArray& setups, int setup, int carve, const QList<int>& ticked,
                            const QJsonArray& tools) {
  ClearancePlan plan;
  QSet<int> listed;
  for (const QJsonValue& mill : clearanceMills(tools)) {
    listed.insert(numberOf(mill.toObject()));
  }
  // The ones that go: in another setup, or of a listed tool not ticked.
  QSet<int> keptTools;
  QSet<int> gone;
  QJsonArray operations;
  for (const QJsonValue& value : setups) {
    const QJsonObject s = value.toObject();
    const bool own = idOf(s) == setup;
    for (const QJsonValue& entry : s.value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = entry.toObject();
      if (own) {
        operations.append(op);
      }
      if (!clearsFor(op, carve)) {
        continue;
      }
      const int tool = op.value(QStringLiteral("tool")).toInt();
      const QString name = op.value(QStringLiteral("name")).toString();
      if (!own || (listed.contains(tool) && !ticked.contains(tool))) {
        plan.commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_operation_delete")},
                                         {QStringLiteral("operation"), idOf(op)}});
        plan.deleted << name;
        gone.insert(idOf(op));
      } else {
        keptTools.insert(tool);
        plan.kept << name;
      }
    }
  }
  QJsonArray remaining;
  for (const QJsonValue& entry : operations) {
    if (!gone.contains(idOf(entry.toObject()))) {
      remaining.append(entry);
    }
  }
  // The ones to add, largest first, each before the first smaller one.
  std::vector<int> adding;
  for (const int tool : ticked) {
    if (!keptTools.contains(tool) && !toolOf(tools, tool).isEmpty() &&
        std::find(adding.begin(), adding.end(), tool) == adding.end()) {
      adding.push_back(tool);
    }
  }
  std::stable_sort(adding.begin(), adding.end(),
                   [&tools](int a, int b) { return diameterOf(tools, a) > diameterOf(tools, b); });
  for (const int tool : adding) {
    const QJsonObject kind{{QStringLiteral("type"), QStringLiteral("v_carve_clearance")},
                           {QStringLiteral("v_carve"), carve}};
    QJsonObject add{{QStringLiteral("cmd"), QStringLiteral("cam_operation_add")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("operation"),
                     QJsonObject{{QStringLiteral("kind"), kind}, {QStringLiteral("tool"), tool}}}};
    const int index = clearanceIndex(remaining, carve, diameterOf(tools, tool), tools);
    const QJsonObject placed{{QStringLiteral("id"), -1 - static_cast<int>(plan.added.size())},
                             {QStringLiteral("tool"), tool},
                             {QStringLiteral("kind"), kind}};
    if (index >= 0) {
      add.insert(QStringLiteral("index"), index);
      remaining.insert(index, placed);
    } else {
      remaining.append(placed);
    }
    plan.commands.append(add);
    const QJsonObject made = toolOf(tools, tool);
    plan.added << QStringLiteral("%1: %2").arg(tool).arg(made.value(QStringLiteral("name")).toString());
  }
  return plan;
}

} // namespace mitcad::cam
