// SPDX-License-Identifier: MIT
// CommandSession: how a cut's preview is drawn (mitcad#6251). Red marks the
// material the cut removes, body by body as the model works it out with the
// preview (the report's `removed_material`), where the preview shows each
// body; the whole tool is a neutral outline, as it also passes through
// bodies the cut leaves alone (left out under Affected components, Local
// Bodies or Objects to Cut). The rest of the session is in
// CommandSession.cpp.
#include <algorithm>
#include <cmath>
#include <memory>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_XYZ.hxx>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

#include "CommandSession.hpp"
#include "DisplayMeshes.hpp"

namespace mitcad {
namespace {

// The middle of the shape's box in the design, "10.000,10.000,5.000".
QString middleOf(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  if (box.IsVoid()) {
    return QStringLiteral("nowhere");
  }
  const gp_XYZ middle = (box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0;
  const auto coordinate = [](double value) {
    // To the thousandth, never "-0.000".
    return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3);
  };
  return QStringLiteral("%1,%2,%3").arg(coordinate(middle.X()), coordinate(middle.Y()), coordinate(middle.Z()));
}

bool holds(const std::vector<std::string>& bodies, const std::string& uid) {
  return std::find(bodies.begin(), bodies.end(), uid) != bodies.end();
}

} // namespace

bool CommandSession::showsCut(const QString& operation) const {
  // (A split's or trim's extended tool has its own look, mitcad#712.)
  return !m_def.extendedToolPreview && (operation == QStringLiteral("cut") || m_def.cutPreview);
}

std::vector<CommandSession::Preview::Removed> CommandSession::removedMaterialOf(
    const QJsonObject& report, const std::vector<BodyDisplay>& displays) const {
  std::vector<Preview::Removed> out;
  const QJsonArray entries = report.value(QStringLiteral("removed_material")).toArray();
  for (qsizetype index = 0; index < entries.size(); ++index) {
    const QJsonObject entry = entries.at(index).toObject();
    Preview::Removed removed;
    removed.shape = m_host.previewRemovedShape(static_cast<std::size_t>(index));
    if (!removed.shape || removed.shape->occt().IsNull()) {
      continue;
    }
    for (const QJsonValue& body : entry.value(QStringLiteral("shown")).toArray()) {
      removed.shown.push_back(body.toString().toStdString());
    }
    const QJsonValue amount = entry.value(QStringLiteral("amount"));
    if (amount.isDouble()) {
      removed.amount = amount.toDouble();
    }
    if (const QJsonValue occurrence = entry.value(QStringLiteral("occurrence")); occurrence.isString()) {
      removed.occurrence = occurrence.toString().toStdString();
      for (const BodyDisplay& body : displays) {
        if (body.occurrence == *removed.occurrence && holds(removed.shown, body.uid)) {
          removed.placement = body.placement;
          break;
        }
      }
    }
    out.push_back(std::move(removed));
  }
  // Bodies whose removed material the kernel could not work out get no red
  // rather than a wrong one.
  QStringList unknown;
  for (const QJsonValue& body : report.value(QStringLiteral("removed_material_unknown")).toArray()) {
    unknown << body.toString();
  }
  if (!unknown.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Preview %1: removed material not worked out: %2")
                              .arg(m_def.name, unknown.join(QStringLiteral(", ")));
  }
  return out;
}

void CommandSession::showCut(const Preview& preview) {
  BRep_Builder builder;
  TopoDS_Compound red;
  builder.MakeCompound(red);
  QStringList logged;
  std::set<std::string> cut; // the bodies the red belongs to
  for (const Preview::Removed& removed : preview.removedMaterial) {
    cut.insert(removed.shown.begin(), removed.shown.end());
    if (!drawsWithoutMeshing(*removed.shape)) {
      continue; // without a mesh after a cancel (mitcad#7825)
    }
    // Once in each occurrence that shows the body or a piece of it; none
    // where the view shows none of them (a hidden body).
    std::set<std::string> occurrences;
    const auto draw = [&](const std::string& uid, const std::string& occurrence, const TopLoc_Location& placement) {
      const TopoDS_Shape placed = removed.shape->occt().Moved(placement);
      builder.Add(red, placed);
      logged << QStringLiteral("%1%2 %3 at %4")
                    .arg(QString::fromStdString(uid),
                         occurrence.empty() ? QString() : QStringLiteral(" in ") + QString::fromStdString(occurrence),
                         removed.amount ? QString::number(*removed.amount, 'f', 3) : QStringLiteral("unmeasured"),
                         middleOf(placed));
    };
    for (const std::vector<BodyDisplay>* shown : {&preview.bodies, &preview.removed}) {
      for (const BodyDisplay& body : *shown) {
        if (!holds(removed.shown, body.uid) || (removed.occurrence && body.occurrence != *removed.occurrence) ||
            !occurrences.insert(body.occurrence).second) {
          continue;
        }
        draw(body.uid, body.occurrence, body.placement);
      }
    }
    // Taken whole in the one occurrence it is machined in, while others
    // still show the body: drawn where it was.
    if (occurrences.empty() && removed.placement && !removed.shown.empty()) {
      draw(removed.shown.front(), *removed.occurrence, *removed.placement);
    }
  }
  // How far the tool reaches: the feature's tool, or the bodies it consumes
  // as tools (Combine's), each where the view showed it.
  TopoDS_Shape reach = preview.tool;
  if (reach.IsNull()) {
    TopoDS_Compound tools;
    builder.MakeCompound(tools);
    bool any = false;
    for (const BodyDisplay& body : preview.removed) {
      const std::shared_ptr<geometry::Shape>& whole = body.uncut ? body.uncut : body.shape;
      if (whole && !whole->occt().IsNull() && cut.count(body.uid) == 0) {
        builder.Add(tools, whole->occt().Moved(body.placement));
        any = true;
      }
    }
    if (any) {
      reach = tools;
    }
  }
  OcctViewer& viewer = m_host.viewer();
  viewer.setPreview(logged.isEmpty() ? TopoDS_Shape() : TopoDS_Shape(red), OcctViewer::PreviewStyle::Remove);
  viewer.setPreviewReach(reach);
  logRemovedMaterial(logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral("; ")));
}

void CommandSession::clearCut() {
  // (The red goes with the tool preview, OcctViewer::setPreview.)
  m_host.viewer().setPreviewReach(TopoDS_Shape());
  logRemovedMaterial(QStringLiteral("none"));
}

void CommandSession::logRemovedMaterial(const QString& removed) {
  // What is drawn red, for UI tests, when it changes: each body with its
  // occurrence, the volume (mm3; a surface body's area, mm2) and the
  // middle of the material's box in the design.
  if (removed != m_loggedRemoved) {
    m_loggedRemoved = removed;
    qDebug().noquote() << QStringLiteral("Preview %1 removes: %2").arg(m_def.name, removed);
  }
}

} // namespace mitcad
