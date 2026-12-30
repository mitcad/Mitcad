// SPDX-License-Identifier: MIT
// The joint highlight (mitcad#523; app/COMMANDS.md, "Joints"): a selected
// joint, as-built joint or constraint set (its browser row, its timeline
// cell) shows what its sides are built on, where the occurrences put it:
//   - each side's geometry (faces, edges, vertices, sketch geometry,
//     construction and origin planes, axes and points, joint origins),
//     side a in orange, side b in green (an as-built joint's motion origin
//     in yellow);
//   - each side's frame where the model resolved it at the marker, a small
//     triad (x red, y green, z in the side's colour);
//   - the occurrences it joins in a faint tint of their side's colour;
//   - a side on a fixed reference, or on an override that moves the
//     origin or turns the axes, shows its frame only; a mount frame (BUILD)
//     its frame and its part; an as-built joint's side its occurrence.
// The pointer over a joint's row in the browser previews it in lighter
// colours. The sides come from the `joints` query
// (framework/JointHighlight.hpp); nothing is asked of the model here.
#include "MainWindow.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <optional>
#include <utility>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include <QJsonArray>
#include <QJsonObject>
#include <QPoint>
#include <QPointF>
#include <QtLogging>

#include "browser/BrowserController.hpp"
#include "commands/CommandSupport.hpp"
#include "framework/JointHighlight.hpp"
#include "framework/Theme.hpp"
#include "library/MountFrames.hpp"

namespace mitcad {

namespace {

// The joint's sides and frames from the role table (mitcad#1041): the X and Y
// axes as the view cube's; the motion origin off the warning's yellow.
const QColor kJointSideA = viewColor(ColorRole::JointA, false);
const QColor kJointSideB = viewColor(ColorRole::JointB, false);
const QColor kJointMotionOrigin = viewColor(ColorRole::JointOrigin, false);
const QColor kTriadX = viewColor(ColorRole::AxisX, false);
const QColor kTriadY = viewColor(ColorRole::AxisY, false);

QColor sideColor(const JointSide& side) {
  if (side.key.startsWith(QLatin1Char('a'))) {
    return kJointSideA;
  }
  if (side.key.startsWith(QLatin1Char('b'))) {
    return kJointSideB;
  }
  return kJointMotionOrigin;
}

gp_Pnt framePoint(const std::array<double, 3>& p) { return gp_Pnt(p[0], p[1], p[2]); }
gp_Vec frameVector(const std::array<double, 3>& v) { return gp_Vec(v[0], v[1], v[2]); }

// An axis of a triad: `length` along `direction` from `origin`; null for
// a direction without length.
TopoDS_Shape axisShape(const gp_Pnt& origin, const gp_Vec& direction, double length) {
  if (direction.Magnitude() < 1e-9 || length <= 0.0) {
    return TopoDS_Shape();
  }
  const gp_Pnt end = origin.Translated(direction.Normalized() * length);
  BRepBuilderAPI_MakeEdge edge(origin, end);
  return edge.IsDone() ? TopoDS_Shape(edge.Edge()) : TopoDS_Shape();
}

QString pointText(const gp_Pnt& p) {
  return QStringLiteral("%1,%2,%3").arg(p.X(), 0, 'f', 1).arg(p.Y(), 0, 'f', 1).arg(p.Z(), 0, 'f', 1);
}

// The side's color as a role of the view, for a drawn joint's Z.
ColorRole sideRole(const JointSide& side) {
  if (side.key.startsWith(QLatin1Char('a'))) {
    return ColorRole::JointA;
  }
  if (side.key.startsWith(QLatin1Char('b'))) {
    return ColorRole::JointB;
  }
  return ColorRole::JointOrigin;
}

// The paths of the occurrences that place `component`, at every level.
void collectPlacings(const QVector<DocumentSnapshot::Occurrence>& level, const QString& component,
                     QStringList& paths) {
  for (const DocumentSnapshot::Occurrence& occurrence : level) {
    if (occurrence.component == component) {
      paths << occurrence.path;
    }
    collectPlacings(occurrence.children, component, paths);
  }
}

} // namespace

QJsonObject MainWindow::jointEntry(const QString& uid) const {
  for (const char* key : {"joints", "constraints"}) {
    for (const QJsonValue& value : m_snapshot.joints.value(QLatin1String(key)).toArray()) {
      if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
        return value.toObject();
      }
    }
  }
  return QJsonObject();
}

void MainWindow::appendJointHighlight(const JointHighlight& joint, bool preview,
                                      std::vector<HighlightDisplay>& highlights, QStringList& lines) const {
  const auto colorOf = [preview](const QColor& color) { return preview ? color.lighter(135) : color; };
  // The joined occurrences: a faint tint (not while previewing), unless a
  // side shows the occurrence itself; their box sizes the triads.
  Bnd_Box box;
  for (const QString& path : joint.occurrences) {
    SelectionItem occurrence{SelectKind::Component, m_snapshot.occurrenceComponent(path), QString(), QString(),
                             path};
    const TopoDS_Shape shape = itemShape(occurrence);
    if (shape.IsNull()) {
      continue;
    }
    BRepBndLib::Add(shape, box);
    const auto side = std::find_if(joint.sides.cbegin(), joint.sides.cend(),
                                   [&path](const JointSide& s) { return s.path == path && !s.ownPath.isEmpty(); });
    const bool part = std::any_of(joint.sides.cbegin(), joint.sides.cend(),
                                  [&path](const JointSide& s) { return s.showsPart && s.path == path; });
    if (preview || part || side == joint.sides.cend()) {
      continue;
    }
    HighlightDisplay tint{occurrence, shape, sideColor(*side)};
    tint.pickable = false;
    tint.light = true;
    highlights.push_back(tint);
  }
  // A triad a tenth of the joined occurrences' size, within reason.
  double size = 10.0;
  if (!box.IsVoid()) {
    size = std::clamp(0.12 * std::sqrt(box.SquareExtent()), 2.0, 250.0);
  }
  const gp_Trsf placement = placementOf(joint.placing).Transformation();
  for (const JointSide& side : joint.sides) {
    const QColor color = colorOf(sideColor(side));
    // The geometry the side is on (its items placed by its occurrences).
    Selection items;
    if (side.showsGeometry) {
      const QJsonObject o = side.geometry.toObject();
      const QString sketch = o.value(QStringLiteral("sketch")).toString();
      if (side.on == QStringLiteral("sketch_curve") && o.contains(QStringLiteral("curves"))) {
        for (const QJsonValue& curve : o.value(QStringLiteral("curves")).toArray()) {
          items.append(SelectionItem{SelectKind::SketchCurve, sketch, curve.toString(), QString()});
        }
      } else if (side.on == QStringLiteral("sketch_curve") && !o.contains(QStringLiteral("curve"))) {
        items.append(SelectionItem{SelectKind::Sketch, sketch, QString(), QString()}); // all its curves
      } else {
        items.append(cmd::itemOf(side.geometry, model()));
      }
    }
    if (side.showsPart && !side.ownPath.isEmpty()) {
      items.append(SelectionItem{SelectKind::Component, m_snapshot.occurrenceComponent(side.path), QString(),
                                 QString(), side.path});
    }
    for (SelectionItem item : items) {
      if (!item.isValid()) {
        continue;
      }
      item.occurrence = side.path;
      const TopoDS_Shape shape = itemShape(item);
      if (shape.IsNull()) {
        continue;
      }
      HighlightDisplay shown{item, shape, color};
      // A click on a side's geometry selects it; the part's bodies take
      // their own clicks.
      shown.pickable = !preview && item.kind != SelectKind::Component;
      highlights.push_back(shown);
    }
    // Its frame: a small triad where the model resolved it.
    if (side.frame) {
      const gp_Pnt origin = framePoint(side.frame->origin).Transformed(placement);
      const std::array<std::pair<std::array<double, 3>, QColor>, 3> axes{
          {{side.frame->x, colorOf(kTriadX)}, {side.frame->y, colorOf(kTriadY)}, {side.frame->z, color}}};
      for (const auto& [direction, axisColor] : axes) {
        const TopoDS_Shape axis = axisShape(origin, frameVector(direction).Transformed(placement),
                                            direction == side.frame->z ? size : size * 0.6);
        if (!axis.IsNull()) {
          HighlightDisplay triad{SelectionItem(), axis, axisColor};
          triad.pickable = false;
          highlights.push_back(triad);
        }
      }
      lines << QStringLiteral("Joint highlight frame %1 at %2 [%3]")
                 .arg(side.row > 0 ? QStringLiteral("row %1 %2").arg(side.row).arg(side.key) : side.key,
                      pointText(origin), joint.name);
    }
  }
  if (!preview) {
    lines << jointHighlightLog(joint);
  }
}

void MainWindow::addJointHighlights(std::vector<HighlightDisplay>& highlights) {
  QStringList lines;
  if (m_mode == Mode::Idle) {
    // Copies: the sides' reads may wait with the window's events running
    // (mitcad#7748, SelectionPasses.hpp).
    const Selection selection = m_selection;
    const SelectionItem hovered = m_jointHover;
    for (const SelectionItem& item : selection) {
      if (item.kind != SelectKind::Feature) {
        continue;
      }
      const QJsonObject entry = jointEntry(item.owner);
      if (!entry.isEmpty()) {
        appendJointHighlight(jointHighlightOf(entry, item.occurrence), false, highlights, lines);
      }
    }
    if (hovered.isValid() && !selection.contains(hovered)) {
      const QJsonObject entry = jointEntry(hovered.owner);
      if (!entry.isEmpty()) {
        QStringList previewLog; // the hover logs itself (previewJoint)
        appendJointHighlight(jointHighlightOf(entry, hovered.occurrence), true, highlights, previewLog);
      }
    }
  }
  const QString logged = lines.isEmpty() ? QStringLiteral("none") : lines.join(QLatin1Char('\n'));
  if (logged == m_loggedJointHighlight) {
    return;
  }
  m_loggedJointHighlight = logged;
  if (lines.isEmpty()) {
    qDebug().noquote() << "Joint highlight: none";
  }
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

QString MainWindow::jointCardBlock(const SelectionItem& item) const {
  if (item.kind != SelectKind::Feature) {
    return QString();
  }
  const QJsonObject entry = jointEntry(item.owner);
  if (entry.isEmpty()) {
    return QString();
  }
  // Two threaded ends: how far the joint is left open (mitcad#6756).
  const QJsonValue gap = entry.value(QStringLiteral("threads")).toObject().value(QStringLiteral("gap"));
  const QString gapText = gap.isDouble() ? cmd::lengthText(gap.toDouble(), *this) : QString();
  const auto name = [this](const QString& uid) {
    const auto found = m_snapshot.bodies.constFind(uid);
    if (found != m_snapshot.bodies.cend()) {
      return found->name;
    }
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    return feature == nullptr ? QString() : mountOriginWords(feature->name); // mitcad#6920
  };
  return jointCardText(jointHighlightOf(entry, item.occurrence), name, gapText);
}

void MainWindow::previewJoint(const QString& uid, const QString& occurrence) {
  if (modelBusy()) {
    return; // the scene is shown again after the job
  }
  SelectionItem item;
  const DocumentSnapshot::Feature* feature = uid.isEmpty() ? nullptr : m_snapshot.feature(uid);
  if (feature != nullptr && !jointEntry(uid).isEmpty()) {
    item = {SelectKind::Feature, uid, QString(), QString(), occurrence};
  }
  if (item == m_jointHover) {
    return;
  }
  m_jointHover = item;
  qDebug().noquote() << QStringLiteral("Joint hover preview: %1")
                            .arg(feature != nullptr && item.isValid() ? feature->name : QStringLiteral("none"));
  if (m_mode == Mode::Idle) {
    updateIdleView();
  }
}

double MainWindow::jointTriadSize(const JointHighlight& joint) const {
  // As the highlight's: a tenth of the joined occurrences' size, within
  // reason.
  Bnd_Box box;
  for (const QString& path : joint.occurrences) {
    const TopoDS_Shape shape =
        itemShape(SelectionItem{SelectKind::Component, m_snapshot.occurrenceComponent(path), QString(), QString(), path});
    if (!shape.IsNull()) {
      BRepBndLib::Add(shape, box);
    }
  }
  return box.IsVoid() ? 10.0 : std::clamp(0.12 * std::sqrt(box.SquareExtent()), 2.0, 250.0);
}

TopoDS_Shape MainWindow::mountJointShape(const SelectionItem& item) const {
  const QJsonObject entry = jointEntry(item.owner);
  if (entry.isEmpty() || (!item.occurrence.isEmpty() && !m_placements.contains(item.occurrence))) {
    return TopoDS_Shape();
  }
  // The side on the mounted component, or on one inside it.
  const JointHighlight joint = jointHighlightOf(entry, item.occurrence);
  const auto side = std::find_if(joint.sides.cbegin(), joint.sides.cend(), [&item](const JointSide& s) {
    return s.frame && (s.path == item.name || s.path.startsWith(item.name + QLatin1Char('/')));
  });
  if (side == joint.sides.cend()) {
    return TopoDS_Shape();
  }
  const gp_Trsf placement = placementOf(joint.placing).Transformation();
  const gp_Pnt origin = framePoint(side->frame->origin).Transformed(placement);
  Bnd_Box box;
  const TopoDS_Shape mounted = itemShape(SelectionItem{
      SelectKind::Component, m_snapshot.occurrenceComponent(item.name), QString(), QString(), item.name});
  if (!mounted.IsNull()) {
    BRepBndLib::Add(mounted, box);
  }
  // How far past the component a line goes: enough to be seen beside it.
  const double past = box.IsVoid() ? 10.0 : std::max(2.0, 0.25 * std::sqrt(box.SquareExtent()));
  TopoDS_Compound lines;
  BRep_Builder builder;
  builder.MakeCompound(lines);
  bool any = false;
  const std::array<std::array<double, 3>, 3> directions{side->frame->x, side->frame->y, side->frame->z};
  for (std::size_t axis = 0; axis < directions.size(); ++axis) {
    gp_Vec along = frameVector(directions[axis]).Transformed(placement);
    if (along.Magnitude() < 1e-9) {
      continue;
    }
    along.Normalize();
    // The component's reach from the origin, both ways.
    double back = 0.0;
    double ahead = 0.0;
    if (!box.IsVoid()) {
      const std::array<gp_Pnt, 2> ends{box.CornerMin(), box.CornerMax()};
      for (std::size_t corner = 0; corner < 8; ++corner) {
        const gp_Pnt at(ends[corner & 1U].X(), ends[(corner >> 1U) & 1U].Y(), ends[(corner >> 2U) & 1U].Z());
        const double reach = gp_Vec(origin, at).Dot(along);
        back = std::min(back, reach);
        ahead = std::max(ahead, reach);
      }
    }
    // Out of the face only to the side the component is on; into what it
    // rests on there is nothing to see.
    const bool normal = axis == 2;
    double from = back - past;
    double to = ahead + past;
    if (normal && ahead >= -back) {
      from = 0.0;
    } else if (normal) {
      to = 0.0;
    }
    BRepBuilderAPI_MakeEdge edge(origin.Translated(along * from), origin.Translated(along * to));
    if (edge.IsDone()) {
      builder.Add(lines, edge.Edge());
      any = true;
    }
  }
  return any ? TopoDS_Shape(lines) : TopoDS_Shape();
}

void MainWindow::appendDrawnJoints(std::vector<DatumDisplay>& datums) {
  QStringList lines;
  m_drawnJointFrames.clear();
  // Not while an input takes no construction geometry (mitcad#394): the
  // triads take clicks as the datums do.
  const auto shownPath = [this](const QString& path) {
    return path.isEmpty() ||
           (m_snapshot.isOccurrenceShown(path) && DocumentSnapshot::isolationReaches(m_snapshot.isolation, path));
  };
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (m_constructionHidden || !feature.isActive() || !m_snapshot.jointDrawn(feature)) {
      continue;
    }
    const QJsonObject entry = jointEntry(feature.uid);
    if (entry.isEmpty()) {
      continue;
    }
    // In every occurrence that places its component, as its Joints rows
    // are listed; the root's joints once.
    QStringList placings;
    if (feature.component == QLatin1String("C0")) {
      placings << QString();
    } else {
      collectPlacings(m_snapshot.occurrences, feature.component, placings);
    }
    for (const QString& placing : std::as_const(placings)) {
      if (!shownPath(placing)) {
        continue; // hidden with its occurrence, or left out by Isolate
      }
      if (!m_snapshot.kindShownAt(QStringLiteral("joints"), placing)) {
        continue; // View › Show's Joints hidden in this subassembly (mitcad#5530)
      }
      const JointHighlight joint = jointHighlightOf(entry, placing);
      const double size = jointTriadSize(joint);
      const gp_Trsf placement = placementOf(joint.placing).Transformation();
      for (const JointSide& side : joint.sides) {
        // A side's frame where the model resolved it, hidden with the
        // occurrence it is on.
        if (!side.frame || !shownPath(side.path)) {
          continue;
        }
        const gp_Pnt origin = framePoint(side.frame->origin).Transformed(placement);
        // x red, y green, z in the side's color and longer, as the
        // highlight's triad.
        const std::array<std::array<double, 3>, 3> directions{side.frame->x, side.frame->y, side.frame->z};
        int axis = 0;
        for (const std::array<double, 3>& direction : directions) {
          DatumDisplay line{feature.uid, SelectKind::Feature,
                            axisShape(origin, frameVector(direction).Transformed(placement),
                                      axis == 2 ? size : size * 0.6)};
          line.occurrence = placing;
          line.geometry = drawnJointGeometry();
          line.axis = axis;
          line.overBodies = true; // where the parts meet, seen through them
          if (axis == 2) {
            line.axisRole = sideRole(side);
          }
          datums.push_back(line);
          ++axis;
        }
        const gp_Vec z = frameVector(side.frame->z).Transformed(placement);
        m_drawnJointFrames.push_back(
            {feature.uid, joint.name, side.key, placing, origin,
             z.Magnitude() < 1e-9 ? origin : origin.Translated(z.Normalized() * size)});
        lines << QStringLiteral("%1 frame %2 at %3%4")
                     .arg(joint.name, side.key, pointText(origin),
                          placing.isEmpty() ? QString() : QStringLiteral(" in %1").arg(placing));
      }
    }
  }
  const QString logged = lines.isEmpty() ? QStringLiteral("none") : lines.join(QStringLiteral("; "));
  if (logged != m_loggedDrawnJoints) {
    m_loggedDrawnJoints = logged;
    qDebug().noquote() << QStringLiteral("Joints drawn: %1").arg(logged);
  }
}

void MainWindow::viewHoveredJoint(const SelectionItem& item) {
  // A drawn joint under the pointer outside commands (mitcad#4351): its
  // Browser row marked as the row under the pointer; anything else takes
  // the mark away.
  SelectionItem joint;
  if (m_mode == Mode::Idle && item.kind == SelectKind::Feature && item.geometry == drawnJointGeometry() &&
      !jointEntry(item.owner).isEmpty()) {
    joint = SelectionItem{SelectKind::Feature, item.owner, QString(), QString(), item.occurrence};
  }
  if (joint == m_viewJointHover) {
    return;
  }
  m_viewJointHover = joint;
  const DocumentSnapshot::Feature* feature = joint.isValid() ? m_snapshot.feature(joint.owner) : nullptr;
  qDebug().noquote() << QStringLiteral("Joint view hover: %1")
                            .arg(feature != nullptr ? feature->name : QStringLiteral("none"));
  if (m_controller) {
    m_controller->browser()->pointFromView(joint.owner, joint.occurrence);
  }
}

QStringList MainWindow::drawnJointPlaces() const {
  QStringList lines;
  for (const DrawnJointFrame& frame : m_drawnJointFrames) {
    // Along its Z line from the far end in: the first place the joint's
    // frame is picked alone, else the first it is picked at, else the
    // line's middle.
    std::optional<QPoint> at;
    std::optional<QPoint> alone;
    for (const double fraction : {0.85, 0.7, 0.55, 0.4}) {
      const gp_Pnt candidate(frame.origin.XYZ() + (frame.zEnd.XYZ() - frame.origin.XYZ()) * fraction);
      const QPoint widget = m_viewer->toWidget(candidate);
      if (m_viewer->overlayCubeArea().contains(widget) || m_viewer->isCovered(QPointF(widget))) {
        continue;
      }
      const std::vector<SelectionItem> items = m_viewer->itemsAt(QPointF(widget));
      if (items.empty() || items.front().owner != frame.uid || items.front().occurrence != frame.occurrence) {
        continue;
      }
      if (!at) {
        at = widget;
      }
      if (items.size() == 1) {
        alone = widget;
        break;
      }
    }
    const QPoint widget = alone   ? *alone
                          : at    ? *at
                                  : m_viewer->toWidget(gp_Pnt((frame.origin.XYZ() + frame.zEnd.XYZ()) / 2.0));
    const QPoint point = m_viewer->mapTo(window(), widget);
    lines << QStringLiteral("Drawn joint %1 frame %2%3 at %4,%5")
                 .arg(frame.name, frame.key,
                      frame.occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + frame.occurrence)
                 .arg(point.x())
                 .arg(point.y());
  }
  return lines;
}

} // namespace mitcad
