// SPDX-License-Identifier: MIT
// Joints in the view (mitcad#55; reference/assemblies.md, "Joints"):
//   - Dragging components: a left drag that starts on a body of a
//     component the joints move pulls the point it started at; per pointer
//     move the model's `joint_drag` says where the occurrences go while
//     every joint holds (nothing changes), and the view shows the bodies
//     there. The release keeps it with `drag_occurrence`, one undo step
//     (the driven motions take their new values). The pointer over such a
//     body gives a hint and stays the one that picks; the move cursor shows
//     while the drag goes on (mitcad#7378). A drag on a body that does not
//     drag says why in the status bar (mitcad#150, dragAnswer).
//   - Assembly Pose (mitcad#3494): a component no joint holds drags freely:
//     its bodies follow the pointer in the view, and the release poses it
//     for the session (`pose_occurrences`: no undo step, no timeline
//     feature; it turns the Assembly Pose on). Its Assembly Pose off, it
//     drags so in idle mode all the same (mitcad#5166), unless an
//     occurrence above it drags by its joints; a component inside the
//     active one is posed on its own, not with the active one
//     (mitcad#6692); Esc during any component's drag puts it back. A
//     joined component whose Assembly Pose is off shows where it is built
//     and does not drag. With several components selected (Browser rows,
//     picks in the view), a drag on a body of one of them poses all of
//     them by the same translation (mitcad#5418, selectionDragAnswer); a
//     selection with one that would not be posed so drags nothing and says
//     which and why.
//   - Animate Joint: a joint's free motion shown back and forth through its
//     range until Esc, Animate Joint again, another command, a change of
//     the timeline's selection or an edit (mitcad#1790; once for an
//     agent's ui_command), frame by frame on the clock, each frame's
//     placements the joint solver's (`joint_poses`, mitcad#1701: the shown
//     bodies moved, nothing recomputed), or with contact sets the preview
//     of the joint driven there (the preview's `placements`), a contact
//     turning it back; the document stays as it is. The Joint and Assembly
//     Constraint panels' Animate plays the motion they make the same way,
//     each frame the panel's feature previewed with the motion there. A
//     flexible occurrence's row offers its component's joints animated
//     inside it, for it alone (mitcad#1805: `joint_poses` with its
//     `occurrence`, the joint solver's frames only).
#include "MainWindow.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QTimer>
#include <QtLogging>

#include <gp_Quaternion.hxx>
#include <gp_Vec.hxx>

#include "browser/BrowserController.hpp"
#include "browser/TimelineWidget.hpp"
#include "framework/AppSettings.hpp"
#include "framework/Json.hpp"
#include "framework/LengthUnits.hpp"
#include "framework/MessageBand.hpp"
#include "framework/ModelShapes.hpp"
#include "framework/TestSync.hpp"
#include "gravity/GravityController.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

QJsonArray xyz(const gp_Pnt& point) { return QJsonArray{point.X(), point.Y(), point.Z()}; }

// What a joint drag pulls toward (mitcad#4053): the pointer's ray when the
// view has one, so that the grabbed point stays under the pointer where the
// joints let it, else the point on the plane facing the viewer.
void addDragTarget(QJsonObject& request, const std::optional<std::pair<gp_Pnt, gp_Dir>>& ray,
                   const gp_Pnt& target) {
  if (ray) {
    const gp_Dir& d = ray->second;
    request.insert(QStringLiteral("ray"), QJsonObject{{QStringLiteral("origin"), xyz(ray->first)},
                                                      {QStringLiteral("direction"), QJsonArray{d.X(), d.Y(), d.Z()}}});
  } else {
    request.insert(QStringLiteral("target"), xyz(target));
  }
}

// The pointer's ray in other coordinates.
std::optional<std::pair<gp_Pnt, gp_Dir>> transformedRay(const std::optional<std::pair<gp_Pnt, gp_Dir>>& ray,
                                                        const gp_Trsf& trsf) {
  if (!ray) {
    return std::nullopt;
  }
  return std::make_pair(ray->first.Transformed(trsf), ray->second.Transformed(trsf));
}

QString rounded(double value) { return QString::number(std::round(value * 1000.0) / 1000.0, 'g', 10); }

constexpr double kDegreesPerRadian = 57.29577951308232;
constexpr double kPi = 3.141592653589793;
// The animation: this many frames through the range (once), or a pass
// from one end to the other (back and forth), this far apart.
constexpr int kAnimationFrames = 36;
constexpr int kFrameMs = 40;
// A slide without limits moves this far either way (mm).
constexpr double kFreeSlide = 25.0;

QString motionValue(bool turn, double value) {
  return turn ? rounded(value * kDegreesPerRadian) + QStringLiteral(" deg") : rounded(value) + QStringLiteral(" mm");
}

// "A", "A and B", "A, B and C".
QString listed(const QStringList& items) {
  if (items.size() <= 1) {
    return items.value(0);
  }
  return QObject::tr("%1 and %2").arg(items.mid(0, items.size() - 1).join(QStringLiteral(", ")), items.last());
}

bool isBodyItem(const SelectionItem& item) {
  return item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex ||
         item.kind == SelectKind::Body;
}

// The unit the last occurrence of `path` (uids from the root) moves with
// in the parent of the outermost flexible occurrence before it, as the
// `joints` query's degrees of freedom give it (`under` and `within`, the
// chain of flexible occurrences it is in, mitcad#1793, mitcad#1805,
// mitcad#2016); empty when none of the occurrences before it is flexible
// up to it, or that parent has no such unit. The outermost chain first, as
// the model's drag takes it.
QJsonObject flexibleUnit(const DocumentSnapshot& snapshot, const QStringList& path,
                         const QHash<QString, const DocumentSnapshot::Occurrence*>& occurrences) {
  const int last = static_cast<int>(path.size()) - 1;
  for (int first = 0; first < last; ++first) {
    bool flexible = true;
    for (int k = first; k < last && flexible; ++k) {
      const DocumentSnapshot::Occurrence* occurrence = occurrences.value(path.at(k));
      flexible = occurrence != nullptr && occurrence->flexible;
    }
    if (!flexible) {
      continue;
    }
    const DocumentSnapshot::Occurrence* holder = first == 0 ? nullptr : occurrences.value(path.at(first - 1));
    const QString parent = first == 0 ? QStringLiteral("C0") : holder != nullptr ? holder->component : QString();
    const QStringList chain = path.mid(first, last - first);
    for (const QJsonValue& value : snapshot.jointDof(parent).value(QStringLiteral("units")).toArray()) {
      const QJsonObject unit = value.toObject();
      QStringList within;
      for (const QJsonValue& o : unit.value(QStringLiteral("within")).toArray()) {
        within << o.toString();
      }
      if (within.isEmpty() && unit.contains(QStringLiteral("under"))) {
        within << unit.value(QStringLiteral("under")).toString();
      }
      if (within == chain && unit.value(QStringLiteral("occurrences")).toArray().contains(path.at(last))) {
        return unit;
      }
    }
  }
  return QJsonObject();
}

// Whether a joint of the unit the occurrence at `path` (uids from the
// root) moves in returns on release (mitcad#2812): its drag springs back.
bool returnsOnRelease(const DocumentSnapshot& snapshot, const QString& path) {
  const QString parent = snapshot.occurrenceComponent(path.section(QLatin1Char('/'), 0, -2));
  const QString uid = path.section(QLatin1Char('/'), -1);
  for (const QJsonValue& unit :
       snapshot.jointDof(parent.isEmpty() ? QStringLiteral("C0") : parent).value(QStringLiteral("units")).toArray()) {
    if (!unit.toObject().value(QStringLiteral("occurrences")).toArray().contains(uid)) {
      continue;
    }
    for (const QJsonValue& joint : unit.toObject().value(QStringLiteral("joints")).toArray()) {
      const QJsonObject limits = snapshot.joint(joint.toString()).value(QStringLiteral("limits")).toObject();
      for (const QJsonValue& limit : limits) {
        if (limit.toObject().value(QStringLiteral("return_on_release")).toBool()) {
          return true;
        }
      }
    }
  }
  return false;
}

} // namespace

void MainWindow::setUpOccurrenceDrag() {
  OccurrenceDrag drag;
  drag.accepts = [this](const SelectionItem& item) { return selectionDragAnswer(item).start; };
  drag.refused = [this](const SelectionItem& item) {
    const QString why = selectionDragAnswer(item).text;
    if (!why.isEmpty()) {
      showHint(why);
      m_dragHint.clear();
      qDebug().noquote() << QStringLiteral("Drag refused: %1").arg(logname::text(why));
    }
  };
  drag.started = [this](const SelectionItem& item, const gp_Pnt& grabbed) { occurrenceDragStarted(item, grabbed); };
  drag.moved = [this](const OccurrencePointer& pointer) { occurrenceDragged(pointer); };
  drag.finished = [this](const OccurrencePointer& pointer, bool cancelled) {
    occurrenceDragFinished(pointer, cancelled);
  };
  m_viewer->setOccurrenceDrag(std::move(drag));
  connect(m_viewer, &OcctViewer::hovered, this, &MainWindow::showDragHint);
}

MainWindow::DragAnswer MainWindow::dragAnswer(const SelectionItem& item) const {
  // A Flex item let hang owns the left button in the view: no
  // occurrence drag starts and no drag hint shows meanwhile (mitcad#1713).
  if (m_gravity != nullptr && m_gravity->isHanging()) {
    return {};
  }
  const bool idle = m_mode == Mode::Idle && !m_session;
  const bool body = isBodyItem(item);
  // In a design without components nothing drags, nor while a command's
  // panel is set aside (mitcad#1844: its animation plays on under a drag).
  if (m_snapshot.occurrences.isEmpty() || (m_session && m_session->suspended()) ||
      (item.occurrence.isEmpty() && !(body && idle))) {
    return {};
  }
  if (item.occurrence.isEmpty()) {
    return {OccurrenceDragStart::Refuse, QString(), false, tr("Bodies of the root component do not move"), false,
            QString(), {}};
  }
  // The occurrences of the snapshot's tree, by uid.
  QHash<QString, const DocumentSnapshot::Occurrence*> occurrences;
  std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> walk =
      [&](const QVector<DocumentSnapshot::Occurrence>& level) {
        for (const DocumentSnapshot::Occurrence& occurrence : level) {
          occurrences.insert(occurrence.uid, &occurrence);
          walk(occurrence.children);
        }
      };
  walk(m_snapshot.occurrences);
  const auto nameOf = [&](const QString& uid) {
    const DocumentSnapshot::Occurrence* occurrence = occurrences.value(uid);
    return occurrence != nullptr ? occurrence->name : uid;
  };
  const QStringList uids = item.occurrence.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  // A body of a component with several bodies (its innermost occurrence's):
  // it does not pose its component unasked (mitcad#5166).
  const DocumentSnapshot::Occurrence* innermost = occurrences.value(uids.last());
  const DocumentSnapshot::Component* innerComponent =
      innermost != nullptr ? m_snapshot.component(innermost->component) : nullptr;
  const QString bodyName = m_snapshot.bodies.value(item.owner).name;
  const bool multiBody = innerComponent != nullptr && innerComponent->bodies.size() > 1 && !bodyName.isEmpty();
  // Whether an occurrence above the one at `depth` is flexible: a part in
  // it moves only by joints (mitcad#2016), it is not posed unasked.
  const auto inFlexibleChain = [&](int depth) {
    for (int k = 0; k + 1 < depth; ++k) {
      const DocumentSnapshot::Occurrence* above = occurrences.value(uids.at(k));
      if (above != nullptr && above->flexible) {
        return true;
      }
    }
    return false;
  };
  // An unjoined occurrence that the model does not pose (mitcad#3494): a
  // copy a pattern places, or a part of a linked design.
  const auto unposable = [&](const DocumentSnapshot::Occurrence& self, const QString& parent) {
    if (!self.pattern.isEmpty()) {
      return tr("%1 is placed by a pattern: it moves only with its pattern").arg(self.name);
    }
    const DocumentSnapshot::Component* holder = m_snapshot.component(parent);
    if (holder != nullptr && (holder->linked || !holder->linkedIn.isEmpty())) {
      return tr("%1 is part of a linked design: it moves only with that design").arg(self.name);
    }
    return QString();
  };
  // From the innermost occurrence out: the first whose parent component has
  // joints and whose unit can move drags; else the innermost reason.
  QString refusal;
  bool unjoined = false; // the innermost reason: no joints of its own
  QString freeIn;        // the flexible occurrence the innermost one is free in
  // The active component's place on the path, when the body is in a
  // component inside it (mitcad#6692): a drag poses what is inside the
  // active component, never that one or what holds it, so that the
  // components inserted into a new design's Component1 drag one by one.
  // 0: not inside it (the root is active, another component is, or the
  // body is the active component's own).
  int activeDepth = 0;
  for (int depth = 1; depth < static_cast<int>(uids.size()); ++depth) {
    const DocumentSnapshot::Occurrence* occurrence = occurrences.value(uids.at(depth - 1));
    if (occurrence != nullptr && occurrence->component == m_snapshot.activeComponent) {
      activeDepth = depth;
    }
  }
  // The outermost occurrence no joint holds that a drag poses although its
  // Assembly Pose is off (mitcad#5166): taken when no occurrence of the
  // path drags otherwise; 0: none.
  int poseDepth = 0;
  DragAnswer answer;
  for (int depth = static_cast<int>(uids.size()); depth >= 1 && answer.path.isEmpty(); --depth) {
    const QString uid = uids.at(depth - 1);
    const DocumentSnapshot::Occurrence* above = depth == 1 ? nullptr : occurrences.value(uids.at(depth - 2));
    const QString parent = depth == 1 ? QStringLiteral("C0") : above != nullptr ? above->component : QString();
    const QJsonObject dof = m_snapshot.jointDof(parent);
    QJsonObject unit;
    for (const QJsonValue& value : dof.value(QStringLiteral("units")).toArray()) {
      if (value.toObject().value(QStringLiteral("occurrences")).toArray().contains(uid)) {
        unit = value.toObject();
      }
    }
    // A free part of flexible occurrences (mitcad#2016): without joints of
    // its own parent component, it drags by the joints of the outermost
    // flexible one's parent, as the model drags it (its unit there,
    // `under` the chain of flexible occurrences it is in).
    const QJsonObject inFlexible =
        depth >= 2 ? flexibleUnit(m_snapshot, uids.mid(0, depth), occurrences) : QJsonObject();
    bool viaFlexible = false;
    if (!inFlexible.isEmpty() && unit.value(QStringLiteral("joints")).toArray().isEmpty()) {
      if (!inFlexible.value(QStringLiteral("joints")).toArray().isEmpty()) {
        unit = inFlexible;
        viaFlexible = true;
      } else if (depth == static_cast<int>(uids.size())) {
        freeIn = nameOf(uids.at(depth - 2));
      }
    }
    const QString name = nameOf(uid);
    const QJsonArray joints = unit.value(QStringLiteral("joints")).toArray();
    const DocumentSnapshot::Occurrence* self = occurrences.value(uid);
    const bool selfGrounded = self != nullptr && self->grounded;
    const bool grounded = selfGrounded || unit.value(QStringLiteral("grounded")).toBool();
    const bool loose = !grounded && ((dof.isEmpty() && !viaFlexible) || (!unit.isEmpty() && joints.isEmpty()));
    const QString notPosed = loose && self != nullptr && !self->joined ? unposable(*self, parent) : QString();
    if (loose && notPosed.isEmpty()) {
      // Its Assembly Pose on (mitcad#3494): it drags freely, posed for the
      // session, with no timeline feature.
      if (self != nullptr && self->assemblyPoseOn && !self->joined) {
        if (depth <= activeDepth) {
          // The active component, or one that holds it, posed before
          // (mitcad#6692): what is inside it drags on its own, or says why
          // it does not.
          break;
        }
        answer.start = OccurrenceDragStart::Drag;
        answer.path = uids.mid(0, depth).join(QLatin1Char('/'));
        answer.text = tr("Drag to pose %1 (Assembly Pose: no timeline feature)").arg(name);
        answer.pose = true;
        continue;
      }
      // Its Assembly Pose off (mitcad#5166): it drags all the same, posed
      // for the session, unless an occurrence above it drags by its
      // joints; the outermost such one, so that a subassembly no joint
      // holds moves as a whole; inside the active component, the outermost
      // one in it (mitcad#6692). Not under a reason found further in, nor
      // inside a flexible occurrence, nor from a body of a component with
      // several bodies.
      if (depth > activeDepth && self != nullptr && !self->joined && refusal.isEmpty() && freeIn.isEmpty() &&
          !multiBody && !inFlexibleChain(depth)) {
        poseDepth = depth;
      }
      // No joints of its own in the parent component; an occurrence above
      // it may drag.
      unjoined = unjoined || refusal.isEmpty();
      continue;
    }
    QString why;
    // A part BUILD placed (mitcad#2088): Placement moves it, not a drag;
    // the model says so in words.
    const QString held = unit.value(QStringLiteral("held")).toString();
    if (!notPosed.isEmpty()) {
      // A pattern's copy or a part of a linked design: the model does not
      // pose it (mitcad#3494).
      why = notPosed;
    } else if (!held.isEmpty()) {
      why = held;
    } else if (grounded) {
      // Grounded itself, or in a rigid group with a grounded occurrence.
      QStringList members;
      for (const QJsonValue& member : unit.value(QStringLiteral("occurrences")).toArray()) {
        const DocumentSnapshot::Occurrence* occurrence = occurrences.value(member.toString());
        if (occurrence != nullptr && occurrence->grounded && member.toString() != uid) {
          members << occurrence->name;
        }
      }
      why = selfGrounded || members.isEmpty()
                ? tr("%1 is grounded").arg(name)
                : tr("%1 is in a rigid group with %2, which is grounded").arg(name, listed(members));
    } else if (unit.isEmpty()) {
      why = tr("The joints of %1 cannot be solved where the components are").arg(m_snapshot.componentName(parent));
    } else if (unit.value(QStringLiteral("dof")).toInt() == 0 && !unit.value(QStringLiteral("mobile")).toBool(true)) {
      // Held fixed by its joints: name them.
      QStringList names;
      QStringList described;
      bool rigid = true;
      for (const QJsonValue& value : joints) {
        const QJsonObject joint = m_snapshot.joint(value.toString());
        const QString kind = joint.value(QStringLiteral("kind")).toString();
        names << joint.value(QStringLiteral("name")).toString(value.toString());
        described << QStringLiteral("%1 (%2)").arg(names.last(), kind);
        rigid = rigid && kind == QStringLiteral("rigid");
      }
      if (names.isEmpty()) {
        why = tr("%1 cannot move").arg(name);
      } else if (!rigid) {
        why = tr("%1 cannot move: %2 hold it").arg(name, listed(described));
      } else if (names.size() == 1) {
        why = tr("%1 cannot move: %2 is rigid").arg(name, names.first());
      } else {
        why = tr("%1 cannot move: %2 are rigid").arg(name, listed(names));
      }
    } else if (self != nullptr && self->joined && !self->assemblyPoseOn) {
      // Shown where it is built (mitcad#3494): not where its joints would
      // drag it from.
      why = tr("%1 shows where it is built: turn on its Assembly Pose in the Browser to drag it").arg(name);
    } else {
      // It drags: its joints' free motions in the hint.
      QStringList free;
      for (const QJsonValue& value : joints) {
        const QJsonObject joint = m_snapshot.joint(value.toString());
        QStringList motions;
        for (const QJsonValue& motion : joint.value(QStringLiteral("motions")).toArray()) {
          motions << motion.toString();
        }
        if (!motions.isEmpty()) {
          free << QStringLiteral("%1: %2").arg(joint.value(QStringLiteral("name")).toString(value.toString()),
                                               motions.join(QStringLiteral(", ")));
        }
      }
      answer.start = OccurrenceDragStart::Drag;
      answer.path = uids.mid(0, depth).join(QLatin1Char('/'));
      answer.text = free.isEmpty() ? tr("Drag to move %1").arg(name)
                                   : tr("Drag to move %1 (%2)").arg(name, free.join(QStringLiteral("; ")));
    }
    if (refusal.isEmpty() && !unjoined) {
      refusal = why;
    }
  }
  // No occurrence of the path drags by its joints, nor is posed: a body of
  // a component no joint holds drags in idle mode all the same, its drag
  // posing the component for the session (mitcad#5166; `pose_occurrence`
  // turns its Assembly Pose on). In a command or a sketch a drag there
  // selects with a window as before.
  if (answer.start != OccurrenceDragStart::Drag && poseDepth > 0 && body && idle) {
    answer.start = OccurrenceDragStart::Drag;
    answer.path = uids.mid(0, poseDepth).join(QLatin1Char('/'));
    answer.text = tr("Drag to pose %1 (Assembly Pose: no timeline feature)").arg(nameOf(uids.at(poseDepth - 1)));
    answer.pose = true;
  }
  if (answer.start == OccurrenceDragStart::Drag) {
    // It would drag, but not now.
    QString now;
    if (m_mode == Mode::Sketch) {
      now = tr("Finish the sketch to drag components");
    } else if (!idle) {
      now = tr("Close the command to drag components");
    } else if (modelBusy()) {
      now = tr("Wait for the computation to finish to drag components");
    }
    if (!now.isEmpty()) {
      return {OccurrenceDragStart::Refuse, QString(), false, now, false, QString(), {}};
    }
    // The window's movement level (mitcad#5279). A pose keeps nothing: it
    // drags in Play and in a read-only window too; the Mode Joints refuses
    // posing, and the drag selects with a window, the hover saying why. A
    // joint drag is kept at Joints and Full; in Play (also a read-only
    // window's) it shows the components moved along the joints, view only.
    if (answer.pose) {
      if (movementLevel() == MovementLevel::Joints) {
        DragAnswer select;
        select.note = posingRefusal();
        return select;
      }
      return answer;
    }
    if (movementLevel() == MovementLevel::Play) {
      answer.viewOnly = true;
      answer.text = tr("%1 (Play: shown only, nothing is kept)").arg(answer.text);
    }
    return answer;
  }
  // Only bodies say why they do not drag; in a command or a sketch, a drag
  // there selects with a window as before.
  if (!body || !idle) {
    return {};
  }
  if (!unjoined && !refusal.isEmpty()) {
    return {OccurrenceDragStart::Refuse, QString(), false, refusal, false, QString(), {}};
  }
  // A free part of a flexible occurrence that no joint of the parent is on
  // (mitcad#2016): it moves only by joints.
  if (!freeIn.isEmpty()) {
    return {OccurrenceDragStart::Refuse, QString(), false,
            tr("%1 has no joints: it is free in %2, which is flexible, and moves only by joints")
                .arg(nameOf(uids.last()), freeIn),
            false, QString(), {}};
  }
  // The innermost occurrence has no joints in its parent component.
  if (multiBody) {
    return {OccurrenceDragStart::Refuse, QString(), false,
            tr("%1 is a body of %2: bodies move only with their component, and %3 has no joints in its parent "
               "component; Create Components from Bodies makes one component per body")
                .arg(bodyName, innerComponent->name, nameOf(uids.last())),
            false, QString(), {}};
  }
  // Its Assembly Pose (mitcad#3494) lets it be posed without a feature.
  return {OccurrenceDragStart::Refuse, QString(), false,
          tr("%1 has no joints in its parent component: turn on its Assembly Pose in the Browser to pose it")
              .arg(nameOf(uids.last())),
          false, QString(), {}};
}

MainWindow::DragAnswer MainWindow::selectionDragAnswer(const SelectionItem& item) const {
  DragAnswer answer = dragAnswer(item);
  if (answer.start != OccurrenceDragStart::Drag || item.occurrence.isEmpty()) {
    return answer;
  }
  // The selected components' occurrences, once each.
  QStringList selected;
  for (const SelectionItem& picked : m_selection) {
    if (picked.kind == SelectKind::Component && !picked.occurrence.isEmpty() &&
        !selected.contains(picked.occurrence)) {
      selected << picked.occurrence;
    }
  }
  const auto within = [](const QString& path, const QString& occurrence) {
    return path == occurrence || path.startsWith(occurrence + QLatin1Char('/'));
  };
  // A body of one of them grabbed: they drag together; else the grabbed
  // body's own drag. The Mode Joints poses nothing (mitcad#5279): there
  // the grabbed body drags on its own, along its joints.
  if (selected.size() < 2 || movementLevel() == MovementLevel::Joints || std::none_of(selected.cbegin(), selected.cend(), [&](const QString& path) {
        return within(item.occurrence, path);
      })) {
    return answer;
  }
  const auto nameAt = [this](const QString& path) {
    std::function<QString(const QVector<DocumentSnapshot::Occurrence>&)> find =
        [&](const QVector<DocumentSnapshot::Occurrence>& level) {
          for (const DocumentSnapshot::Occurrence& occurrence : level) {
            if (occurrence.path == path) {
              return occurrence.name;
            }
            const QString inside = find(occurrence.children);
            if (!inside.isEmpty()) {
              return inside;
            }
          }
          return QString();
        };
    const QString name = find(m_snapshot.occurrences);
    return name.isEmpty() ? path : name;
  };
  // Each as a drag on a body of its own would move it: posed, the
  // occurrence no joint holds or the free subassembly it moves with.
  QStringList posed;
  for (const QString& path : std::as_const(selected)) {
    SelectionItem body;
    body.kind = SelectKind::Body;
    body.occurrence = path;
    const DragAnswer own = dragAnswer(body);
    if (own.start == OccurrenceDragStart::Drag && own.pose) {
      if (!posed.contains(own.path)) {
        posed << own.path;
      }
      continue;
    }
    QString why;
    if (own.start == OccurrenceDragStart::Drag) {
      why = tr("its joints move %1: drag it on its own").arg(nameAt(path));
    } else if (!own.text.isEmpty()) {
      why = own.text;
    } else {
      why = tr("%1 cannot be posed").arg(nameAt(path));
    }
    DragAnswer refused;
    refused.start = OccurrenceDragStart::Refuse;
    refused.text = tr("The selected components do not drag together: %1").arg(why);
    return refused;
  }
  // One inside another moves with it.
  QStringList group;
  for (const QString& path : std::as_const(posed)) {
    const bool inside = std::any_of(posed.cbegin(), posed.cend(), [&](const QString& other) {
      return other != path && path.startsWith(other + QLatin1Char('/'));
    });
    if (!inside) {
      group << path;
    }
  }
  if (group.size() < 2) {
    return answer; // they move as one
  }
  QStringList names;
  for (const QString& path : std::as_const(group)) {
    if (within(item.occurrence, path)) {
      answer.path = path;
    }
    names << nameAt(path);
  }
  answer.start = OccurrenceDragStart::Drag;
  answer.pose = true;
  answer.viewOnly = false; // a pose keeps nothing in any Mode (mitcad#5279)
  answer.group = group;
  answer.text = tr("Drag to pose %1 together (Assembly Pose: no timeline feature)").arg(listed(names));
  return answer;
}

void MainWindow::showDragHint(const SelectionItem& item) {
  const DragAnswer answer = item.isValid() ? selectionDragAnswer(item) : DragAnswer();
  const bool drag = answer.start == OccurrenceDragStart::Drag;
  // Where the drag selects with a window instead, why (mitcad#5279).
  const QString hint = drag ? answer.text : answer.note;
  if (hint == m_dragHint) {
    return;
  }
  if (!hint.isEmpty()) {
    showHint(hint);
  } else if (m_statusLabel->text() == m_dragHint) {
    showHint(QString());
  }
  m_dragHint = hint;
  qDebug().noquote() << QStringLiteral("Drag hint: %1")
                            .arg(hint.isEmpty() ? QStringLiteral("none") : logname::text(hint));
}

void MainWindow::occurrenceDragStarted(const SelectionItem& item, const gp_Pnt& grabbed) {
  const DragAnswer answer = selectionDragAnswer(item);
  if (answer.start != OccurrenceDragStart::Drag) {
    return;
  }
  // A drag ends an animation (mitcad#1790): it drags the design as it is.
  stopAnimation(QStringLiteral("a drag started"));
  const QString path = answer.path;
  OccurrenceDragState state;
  state.path = path;
  const QString parent = path.section(QLatin1Char('/'), 0, -2);
  state.parent = parent.isEmpty() ? gp_Trsf() : m_placements.value(parent);
  state.grabbed = grabbed.Transformed(state.parent.Inverted());
  state.target = state.grabbed;
  state.reached = state.grabbed;
  state.serial = ++m_dragSerial;
  state.bodies = OcctViewer::BodyPoses(m_viewer->shownBodies());
  std::function<QString(const QVector<DocumentSnapshot::Occurrence>&)> nameOf =
      [&](const QVector<DocumentSnapshot::Occurrence>& level) {
        for (const DocumentSnapshot::Occurrence& occurrence : level) {
          if (occurrence.path == path) {
            return occurrence.name;
          }
          const QString inside = nameOf(occurrence.children);
          if (!inside.isEmpty()) {
            return inside;
          }
        }
        return QString();
      };
  state.name = nameOf(m_snapshot.occurrences);
  state.pose = answer.pose; // mitcad#3494
  // Several selected components together (mitcad#5418): named in the log
  // as a list, in the selection's order.
  state.group = answer.group;
  if (!state.group.isEmpty()) {
    QStringList names;
    for (const QString& member : std::as_const(state.group)) {
      std::function<QString(const QVector<DocumentSnapshot::Occurrence>&)> find =
          [&](const QVector<DocumentSnapshot::Occurrence>& level) {
            for (const DocumentSnapshot::Occurrence& occurrence : level) {
              if (occurrence.path == member) {
                return occurrence.name;
              }
              const QString inside = find(occurrence.children);
              if (!inside.isEmpty()) {
                return inside;
              }
            }
            return QString();
          };
      names << find(m_snapshot.occurrences);
    }
    state.name = names.join(QStringLiteral(", "));
  }
  state.viewOnly = answer.viewOnly; // mitcad#5279
  m_drag = state;
  const QString purpose = state.pose ? (state.group.isEmpty() ? QStringLiteral(" to pose it")
                                                              : QStringLiteral(" to pose them"))
                          : state.viewOnly ? QStringLiteral(" to show it moved (Play)")
                                           : QString();
  qDebug().noquote() << QStringLiteral("Drag of %1 started at (%2, %3, %4)%5")
                            .arg(state.name, rounded(state.grabbed.X()), rounded(state.grabbed.Y()),
                                 rounded(state.grabbed.Z()), purpose);
  // Only now (mitcad#7378): over a component that would drag, the pointer
  // stays the one that picks its edges and faces.
  m_viewer->setDragCursor(true);
}

namespace {

// A pose's drag (mitcad#3494): how far it moved the grabbed point, in the
// design's coordinates.
gp_Vec poseMotion(const gp_Trsf& parent, const gp_Pnt& grabbed, const gp_Pnt& target) {
  return gp_Vec(grabbed, target).Transformed(parent);
}

} // namespace

void MainWindow::occurrenceDragged(const OccurrencePointer& pointer) {
  if (!m_drag) {
    return;
  }
  m_drag->target = pointer.target.Transformed(m_drag->parent.Inverted());
  m_drag->ray = transformedRay(pointer.ray, m_drag->parent.Inverted());
  m_drag->pointer = pointer.position;
  // A pose's drag (mitcad#3494): the occurrence and what is in it follow
  // the pointer at once, shown moved; nothing is asked of the model until
  // the release.
  if (m_drag->pose) {
    gp_Trsf moved;
    moved.SetTranslation(poseMotion(m_drag->parent, m_drag->grabbed, m_drag->target));
    // The selected components dragged together (mitcad#5418) all by it.
    const QStringList paths = m_drag->group.isEmpty() ? QStringList{m_drag->path} : m_drag->group;
    // Only their bodies are given to the view (mitcad#7018); a nested copy
    // stays on its sheet (mitcad#3758).
    const std::vector<BodyDisplay>& bodies = m_drag->bodies.bodies();
    OcctViewer::BodyPoses::Moved places;
    for (const QString& path : paths) {
      for (const std::size_t index : m_drag->bodies.under(path.toStdString())) {
        places.insert_or_assign(index, TopLoc_Location(moved * bodies[index].placement.Transformation()));
      }
    }
    logPoseNestCopies(bodies, QStringLiteral("a drag"));
    m_viewer->poseBodies(m_drag->bodies, places, OcctViewer::BodiesUpdate::Design);
    return;
  }
  m_drag->preview.moved();
  queryDragPreview();
}

// The preview is a job off the UI thread (mitcad#3048): with contact sets
// its check can take long (bodies whose boxes meet are checked by a
// boolean at each sample), and the view keeps answering meanwhile. One
// query at a time: the mouse moves that come while it runs are merged
// into the next one, to where the mouse is then. Each goes on from where
// the last one ended (`from`), so it checks only the way since then.
void MainWindow::queryDragPreview() {
  if (!m_drag || !m_drag->preview.asks()) {
    return;
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("joint_drag")},
                      {QStringLiteral("occurrence"), m_drag->path},
                      {QStringLiteral("point"), xyz(m_drag->grabbed)},
                      {QStringLiteral("from"), xyz(m_drag->reached)}};
  addDragTarget(request, m_drag->ray, m_drag->target);
  const quint64 serial = m_drag->serial;
  const QPointF pointer = m_drag->pointer;
  const bool started = queryInJob(
      QStringLiteral("drag preview"), request, this,
      [this, serial, pointer](const QJsonObject& answer, bool cancelled, const QString& error) {
        if (!m_drag || m_drag->serial != serial) {
          return; // the drag ended meanwhile
        }
        m_drag->preview.answered();
        // Refused or given up: the bodies stay where the last move put them.
        if (!cancelled && error.isEmpty()) {
          m_drag->refused.clear();
          m_viewer->setDragCursor(true);
          showDragAnswer(answer, pointer);
        } else if (!cancelled && error != m_drag->refused) {
          // Refused (mitcad#3345: joints that do not hold where the
          // components are shown keep a drag from starting there): said
          // once as a refused drag is, the components where they are.
          m_drag->refused = error;
          m_viewer->setDragCursor(false); // nothing moves
          showHint(error);
          m_dragHint.clear();
          qDebug().noquote() << QStringLiteral("Drag refused: %1").arg(logname::text(error));
        }
        queryDragPreview();
      });
  // Another job (not this drag's) holds the model: asked again once it
  // ends, to where the pointer is then, also when it rests (mitcad#7018).
  if (m_drag->preview.waitsForModel(started)) {
    whenIdle(this, [this, serial] {
      if (m_drag && m_drag->serial == serial) {
        m_drag->preview.idle();
        queryDragPreview();
      }
    });
  }
}

void MainWindow::showDragAnswer(const QJsonObject& answer, const QPointF& pointer) {
  if (!m_drag) {
    return;
  }
  const QJsonArray reached = answer.value(QStringLiteral("reached")).toArray();
  if (reached.size() == 3) {
    m_drag->reached = gp_Pnt(reached.at(0).toDouble(), reached.at(1).toDouble(), reached.at(2).toDouble());
  }
  // Where the grabbed point is shown (`at`, in the design) next to the
  // pointer the preview was asked for (UI tests, mitcad#4053).
  const auto logShown = [this, &pointer](const gp_Pnt& at) {
    const QPointF shown = m_viewer->toWidgetF(at);
    qDebug().noquote() << QStringLiteral("Drag preview of %1: grabbed point at (%2, %3), pointer at (%4, %5)")
                              .arg(m_drag->name, QString::number(shown.x(), 'f', 1), QString::number(shown.y(), 'f', 1),
                                   QString::number(pointer.x(), 'f', 1), QString::number(pointer.y(), 'f', 1));
  };
  // A contact set stops it where the bodies touch (mitcad#454).
  const QJsonObject contact = answer.value(QStringLiteral("contact")).toObject();
  const QString touching = contact.isEmpty() ? QString() : contactText(contact);
  if (touching != m_drag->contact) {
    m_drag->contact = touching;
    if (!touching.isEmpty()) {
      showHint(tr("Stopped at contact: %1").arg(touching));
      qDebug().noquote() << QStringLiteral("Drag of %1 stopped at contact: %2").arg(m_drag->name, touching);
    }
  }
  // Where the drag shows the occurrences in the design (`design`: each
  // path from the root that moves, also inside a flexible occurrence,
  // mitcad#1793).
  if (answer.contains(QStringLiteral("design"))) {
    showPreviewPlacements({{QStringLiteral("placements"), answer.value(QStringLiteral("design"))}}, m_drag->bodies,
                          OcctViewer::BodiesUpdate::Design);
    logShown(m_drag->reached.Transformed(m_drag->parent));
    return;
  }
  // Each occurrence that moves: from where it is shown to where the drag
  // puts it, in the design; what is inside it moves along.
  const QString parent = m_drag->path.section(QLatin1Char('/'), 0, -2);
  QHash<QString, gp_Trsf> moves;
  for (const QJsonValue& value : answer.value(QStringLiteral("placements")).toArray()) {
    const QJsonObject placement = value.toObject();
    const QString uid = placement.value(QStringLiteral("occurrence")).toString();
    const QString path = parent.isEmpty() ? uid : parent + QLatin1Char('/') + uid;
    const gp_Trsf now = m_drag->parent * trsfOf(placement.value(QStringLiteral("transform")).toArray());
    moves.insert(path, now * m_placements.value(path).Inverted());
  }
  // Only their bodies are given to the view (mitcad#7018); a nested copy
  // stays on its sheet (mitcad#3758).
  const std::vector<BodyDisplay>& bodies = m_drag->bodies.bodies();
  OcctViewer::BodyPoses::Moved places;
  for (auto it = moves.cbegin(); it != moves.cend(); ++it) {
    for (const std::size_t index : m_drag->bodies.under(it.key().toStdString())) {
      places.try_emplace(index, TopLoc_Location(it.value() * bodies[index].placement.Transformation()));
    }
  }
  logPoseNestCopies(bodies, QStringLiteral("a drag"));
  m_viewer->poseBodies(m_drag->bodies, places, OcctViewer::BodiesUpdate::Design);
  logShown(m_drag->grabbed.Transformed(m_drag->parent).Transformed(moves.value(m_drag->path)));
}

void MainWindow::occurrenceDragFinished(const OccurrencePointer& pointer, bool cancelled) {
  if (!m_drag) {
    return;
  }
  OccurrenceDragState state = *m_drag;
  m_drag.reset();
  // A preview still running is given up (mitcad#3048): its answer would
  // come after the drag; the release goes on from the last one shown.
  if (state.preview.querying()) {
    m_documentSession->cancelJob();
  }
  if (cancelled) {
    qDebug().noquote() << QStringLiteral("Drag of %1 cancelled").arg(state.name);
    whenIdle(this, [this] { refreshScene(); });
    return;
  }
  state.target = pointer.target.Transformed(state.parent.Inverted());
  state.ray = transformedRay(pointer.ray, state.parent.Inverted());
  // A pose's release (mitcad#3494): posed where the drag left it, for the
  // session; no step of the design, no timeline feature. The poses' own
  // history takes it back (mitcad#7378, stepPose).
  if (state.pose) {
    whenIdle(this, [this, state] {
      const gp_Vec by = poseMotion(state.parent, state.grabbed, state.target);
      // Several selected components (mitcad#5418): each posed by the same
      // translation, in one step.
      const QStringList paths = state.group.isEmpty() ? QStringList{state.path} : state.group;
      // Where they were and which were posed already (mitcad#6028: what
      // the warning's Reset Pose or Put Back puts back).
      const QHash<QString, gp_Trsf> before = m_placements;
      QStringList wasPosed;
      for (const QString& path : paths) {
        if (const DocumentSnapshot::Occurrence* occurrence = occurrenceAtPath(m_snapshot.occurrences, path);
            occurrence != nullptr && occurrence->posed) {
          wasPosed << path;
        }
      }
      QJsonObject result;
      const bool posed = runModelCommand(
          {{QStringLiteral("cmd"), QStringLiteral("pose_occurrences")},
           {QStringLiteral("occurrences"), QJsonArray::fromStringList(paths)},
           {QStringLiteral("by"), QJsonObject{{QStringLiteral("translation"), QJsonArray{by.X(), by.Y(), by.Z()}}}}},
          &result);
      if (!posed) {
        refreshScene(); // the bodies back where they are
        return;
      }
      const QJsonValue step = result.value(QStringLiteral("step"));
      if (step.isDouble()) {
        qDebug().noquote() << QStringLiteral("Posed %1 by (%2, %3, %4)")
                                  .arg(state.name, rounded(by.X()), rounded(by.Y()), rounded(by.Z()));
      } else {
        // Released where it started: nothing is posed, no step (mitcad#7378).
        qDebug().noquote() << QStringLiteral("Drag of %1 moved nothing").arg(state.name);
      }
      DragWarning warning;
      warning.pose = true;
      warning.paths = paths;
      warning.wasPosed = wasPosed;
      warning.step = step.toInteger(-1);
      warnAfterDrag(std::move(warning), movedOccurrences(before), state.path, before);
    });
    return;
  }
  // Play's joint drag (mitcad#5279): the components stay shown where the
  // last preview put them (contact sets stopped it there, motion links
  // moved what they drive); nothing is written. A joint of the drag whose
  // motion returns on release (mitcad#2812) springs back as a kept drag
  // would: the components shown where they are built again.
  if (state.viewOnly) {
    if (returnsOnRelease(m_snapshot, state.path)) {
      qDebug().noquote() << QStringLiteral("Drag of %1 in Play returned on release").arg(state.name);
      whenIdle(this, [this] { refreshScene(); });
      return;
    }
    keepPlayMotion(state.name);
    return;
  }
  // A joint of the drag that returns on release springs back: no warning
  // after it (mitcad#6028).
  const bool springs = returnsOnRelease(m_snapshot, state.path);
  // Not inside the view's mouse event: the command is a job.
  whenIdle(this, [this, state, springs] {
    // The contact sets checked from where the last preview ended
    // (mitcad#3048): only the way since then. Toward the pointer's ray
    // where the view has one (mitcad#4053).
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drag_occurrence")},
                        {QStringLiteral("occurrence"), state.path},
                        {QStringLiteral("point"), xyz(state.grabbed)},
                        {QStringLiteral("from"), xyz(state.reached)}};
    addDragTarget(command, state.ray, state.target);
    // Where the components were (mitcad#6028: what the warning measures).
    const QHash<QString, gp_Trsf> before = m_placements;
    QJsonObject result;
    if (!runModelCommand(command, &result)) {
      refreshScene(); // the bodies back where they are
      return;
    }
    QStringList values;
    // Each joint's values, "in Hinge:1" for a flexible occurrence's own
    // (mitcad#1793).
    const auto addValues = [this, &values](const QJsonObject& joints, const QString& in) {
      for (auto it = joints.begin(); it != joints.end(); ++it) {
        const QJsonObject motions = it.value().toObject();
        for (auto motion = motions.begin(); motion != motions.end(); ++motion) {
          const bool turn = motion.key().startsWith(QLatin1Char('r'));
          const double value = motion.value().toDouble() * (turn ? 57.29577951308232 : 1.0);
          values << QStringLiteral("%1 %2 %3 %4%5")
                        .arg(m_snapshot.feature(it.key()) != nullptr ? m_snapshot.feature(it.key())->name : it.key(),
                             motion.key(), rounded(value), turn ? QStringLiteral("deg") : QStringLiteral("mm"),
                             in.isEmpty() ? QString() : QStringLiteral(" in ") + in);
        }
      }
    };
    addValues(result.value(QStringLiteral("values")).toObject(), QString());
    const QJsonObject flexible = result.value(QStringLiteral("flexible_values")).toObject();
    for (auto it = flexible.begin(); it != flexible.end(); ++it) {
      std::function<QString(const QVector<DocumentSnapshot::Occurrence>&)> nameOf =
          [&](const QVector<DocumentSnapshot::Occurrence>& level) {
            for (const DocumentSnapshot::Occurrence& occurrence : level) {
              if (occurrence.uid == it.key()) {
                return occurrence.name;
              }
              const QString inside = nameOf(occurrence.children);
              if (!inside.isEmpty()) {
                return inside;
              }
            }
            return QString();
          };
      const QString name = nameOf(m_snapshot.occurrences);
      addValues(it.value().toObject(), name.isEmpty() ? it.key() : name);
    }
    // Where the grabbed point went (toward the ray, mitcad#4053), else
    // where it was pulled to.
    const QJsonArray reached = result.value(QStringLiteral("reached")).toArray();
    const gp_Pnt to = reached.size() == 3
                          ? gp_Pnt(reached.at(0).toDouble(), reached.at(1).toDouble(), reached.at(2).toDouble())
                          : state.target;
    qDebug().noquote() << QStringLiteral("Dragged %1 to (%2, %3, %4)%5")
                              .arg(state.name, rounded(to.X()), rounded(to.Y()), rounded(to.Z()),
                                   values.isEmpty() ? QString() : QStringLiteral(": ") + values.join(QStringLiteral(", ")));
    const QJsonObject contact = result.value(QStringLiteral("contact")).toObject();
    if (!contact.isEmpty()) {
      showStatus(tr("Stopped at contact: %1").arg(contactText(contact)), NoticeLevel::Information);
      qDebug().noquote() << QStringLiteral("Dragged %1 to where it touches: %2").arg(state.name, contactText(contact));
    }
    // The warning with Undo (mitcad#6028), after the contact's notice; none
    // when a joint of the drag sprang back on release.
    if (springs) {
      qDebug().noquote() << QStringLiteral("Drag warning: none, %1 returned on release").arg(state.name);
    } else {
      warnAfterDrag(DragWarning(), movedOccurrences(before), state.path, before);
    }
  });
}

// ---------------------------------------------------------------------------
// Warn after dragging a component (mitcad#6028, GitHub mitcad/Mitcad#1863)

namespace {

// A placement moved by less than this is where it was: 0.1 µm, and a
// rotation's matrix entries 1e-7 apart (a re-solved joint's noise).
constexpr double kSamePlaceMm = 1e-4;
constexpr double kSameTurn = 1e-7;

bool samePlacement(const gp_Trsf& a, const gp_Trsf& b) {
  for (int row = 1; row <= 3; ++row) {
    for (int column = 1; column <= 3; ++column) {
      if (std::abs(a.Value(row, column) - b.Value(row, column)) > kSameTurn) {
        return false;
      }
    }
  }
  return (a.TranslationPart() - b.TranslationPart()).Modulus() <= kSamePlaceMm;
}

// The parent's path of `path` (uids from the root), empty at the root.
QString parentPath(const QString& path) { return path.section(QLatin1Char('/'), 0, -2); }

} // namespace

const DocumentSnapshot::Occurrence* MainWindow::occurrenceAtPath(const QVector<DocumentSnapshot::Occurrence>& level,
                                                                 const QString& path) {
  for (const DocumentSnapshot::Occurrence& occurrence : level) {
    if (occurrence.path == path) {
      return &occurrence;
    }
    if (path.startsWith(occurrence.path + QLatin1Char('/'))) {
      return occurrenceAtPath(occurrence.children, path);
    }
  }
  return nullptr;
}

QStringList MainWindow::movedOccurrences(const QHash<QString, gp_Trsf>& before) const {
  QHash<QString, gp_Trsf> moves;
  for (auto it = m_placements.cbegin(); it != m_placements.cend(); ++it) {
    const auto was = before.constFind(it.key());
    if (was == before.cend() || samePlacement(it.value(), was.value())) {
      continue;
    }
    moves.insert(it.key(), it.value() * was.value().Inverted());
  }
  QStringList moved;
  for (auto it = moves.cbegin(); it != moves.cend(); ++it) {
    // One that moved with an occurrence it is in, as that one did, is not
    // named on its own.
    bool along = false;
    for (QString up = parentPath(it.key()); !up.isEmpty() && !along; up = parentPath(up)) {
      const auto outer = moves.constFind(up);
      along = outer != moves.cend() && samePlacement(outer.value(), it.value());
    }
    if (!along) {
      moved << it.key();
    }
  }
  moved.sort();
  return moved;
}

void MainWindow::warnAfterDrag(DragWarning warning, const QStringList& paths, const QString& primary,
                               const QHash<QString, gp_Trsf>& before) {
  if (!GeneralSettings::load().warnAfterDrag) {
    return; // the preference off: nothing differs
  }
  if (paths.isEmpty()) {
    // Refused, returned on release or released where it started.
    qDebug().noquote() << QStringLiteral("Drag warning: none, nothing moved");
    return;
  }
  // The dragged occurrence first (or the moved one it is in), the others
  // in the order of their paths.
  QStringList ordered = paths;
  for (int i = 0; i < ordered.size(); ++i) {
    if (primary == ordered.at(i) || primary.startsWith(ordered.at(i) + QLatin1Char('/'))) {
      ordered.move(i, 0);
      break;
    }
  }
  const QString measured = ordered.first();
  QStringList names;
  for (const QString& path : std::as_const(ordered)) {
    const DocumentSnapshot::Occurrence* occurrence = occurrenceAtPath(m_snapshot.occurrences, path);
    names << (occurrence != nullptr ? occurrence->name : path.section(QLatin1Char('/'), -1));
  }
  // How far it moved from where the drag started: a turn in degrees (a
  // hinge's), else how far its origin moved, in the design's unit.
  const gp_Trsf was = before.value(measured);
  const gp_Trsf now = m_placements.value(measured);
  const gp_Trsf move = now * was.Inverted();
  gp_Vec axis;
  double angle = 0.0;
  move.GetRotation().GetVectorAndAngle(axis, angle);
  angle = std::abs(angle);
  if (angle > kPi) {
    angle = 2.0 * kPi - angle;
  }
  const double degrees = angle * kDegreesPerRadian;
  const bool turned = degrees >= 0.01;
  const double distance = (now.TranslationPart() - was.TranslationPart()).Modulus();
  const QString amount = turned ? turnInDegrees(degrees) : lengthInUnit(distance, m_snapshot.lengthUnit);
  const QString who = listed(names);
  const bool several = names.size() > 1;
  QString text;
  if (turned) {
    text = several ? tr("%1 turned %2 from where they were").arg(who, amount)
                   : tr("%1 turned %2 from where it was").arg(who, amount);
  } else {
    text = several ? tr("%1 moved %2 from where they were").arg(who, amount)
                   : tr("%1 moved %2 from where it was").arg(who, amount);
  }
  warning.design = m_mcpDocumentId;
  if (warning.pose) {
    for (const QString& path : std::as_const(warning.paths)) {
      warning.after.insert(path, m_placements.value(path));
    }
  } else {
    // The kept drag's step: Undo while it is the design's state.
    const QJsonObject document = query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
    warning.revision = document.value(QStringLiteral("revision")).toInteger(-1);
    warning.undo = document.value(QStringLiteral("undo")).toString();
    if (warning.revision < 0 || warning.undo.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drag warning: none, the drag left no undo step");
      return;
    }
  }
  // Reset Pose only where it does what the Browser's does: every dragged
  // component back where it is built. One posed before the drag goes back
  // to that pose: Put Back (mitcad#6065).
  const QString action = !warning.pose               ? tr("Undo")
                         : warning.wasPosed.isEmpty() ? tr("Reset Pose")
                                                      : tr("Put Back");
  warning.text = text;
  warning.tooltip = warning.pose ? tr("Puts the posed components back where they were before the drag")
                                 : tr("Takes the drag back: the components go back where they were before it");
  const QString tooltip = warning.tooltip;
  m_dragWarning = std::move(warning);
  qDebug().noquote() << QStringLiteral("Drag warning: %1 (%2 offered)").arg(logname::text(text), action);
  showActionStatus(text, NoticeLevel::Warning, action, [this] { takeBackDrag(); }, QString(), tooltip);
}

bool MainWindow::dragWarningAvailable(const DragWarning& warning) const {
  if (warning.design != m_mcpDocumentId) {
    return false;
  }
  if (warning.pose) {
    // The posed components still where the drag left them.
    for (auto it = warning.after.cbegin(); it != warning.after.cend(); ++it) {
      const auto now = m_placements.constFind(it.key());
      if (now == m_placements.cend() || !samePlacement(now.value(), it.value())) {
        return false;
      }
    }
    return true;
  }
  // The kept drag's step still the design's state: no other change, no
  // undo, after it.
  const QJsonObject document = query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
  return document.value(QStringLiteral("revision")).toInteger(-1) == warning.revision &&
         document.value(QStringLiteral("undo")).toString() == warning.undo;
}

void MainWindow::takeBackDrag() {
  if (!m_dragWarning) {
    return;
  }
  // Used once: the message is the stub now.
  const DragWarning offered = *std::exchange(m_dragWarning, std::nullopt);
  if (!dragWarningAvailable(offered)) {
    // A stale message never takes back another change.
    qDebug().noquote() << QStringLiteral("Drag warning: put back refused, the design changed after the drag");
    showStatus(tr("Could not put the dragged components back. The design changed after the drag."),
               NoticeLevel::Error);
    return;
  }
  if (m_mode != Mode::Idle) {
    qDebug().noquote() << QStringLiteral("Drag warning: put back refused, a sketch or a command is open");
    showHint(tr("Finish the open sketch or command first, then undo the drag."));
    return;
  }
  if (!offered.pose) {
    qDebug().noquote() << QStringLiteral("Drag warning: Undo of %1").arg(offered.undo);
    undo();
    return;
  }
  // The drag's step in the poses' history taken back (mitcad#7378), also
  // when the design changed since: each posed component as it was before
  // the drag. The last change, it is Undo's own, and Redo drags again.
  QJsonObject result;
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("undo_pose")}, {QStringLiteral("step"), offered.step}},
                       &result)) {
    return;
  }
  if (!result.value(QStringLiteral("step")).isDouble()) {
    // Posed otherwise since, to the same place: nothing of the drag is left.
    showStatus(tr("Could not put the dragged components back. The design changed after the drag."),
               NoticeLevel::Error);
  } else {
    const QString how = offered.wasPosed.isEmpty() ? QStringLiteral("Reset Pose") : QStringLiteral("Put Back");
    qDebug().noquote() << QStringLiteral("Drag warning: %1 of %2").arg(how, offered.paths.join(QStringLiteral(", ")));
  }
}

// ---------------------------------------------------------------------------
// Undo and Redo of the drags that posed components (mitcad#7378, GitHub
// mitcad/Mitcad#2013)

bool MainWindow::poseStepNext(bool back) const {
  if (m_mode != Mode::Idle || drawingOpen() || sheetSketchOpen() || modelBusy()) {
    return false;
  }
  return query({{QStringLiteral("query"), QStringLiteral("document")}})
      .toObject()
      .value(back ? QStringLiteral("pose_undo") : QStringLiteral("pose_redo"))
      .isDouble();
}

bool MainWindow::stepPose(bool back) {
  if (!poseStepNext(back)) {
    return false;
  }
  QJsonObject result;
  if (runModelCommand({{QStringLiteral("cmd"), back ? QStringLiteral("undo_pose") : QStringLiteral("redo_pose")}},
                      &result)) {
    qDebug().noquote() << (back ? "Undo:" : "Redo:") << result.value(QStringLiteral("label")).toString();
  }
  return true;
}

bool MainWindow::changesNothing(const CommandDef& def) const {
  return readOnlyCommand(def) || (def.id == QLatin1String("edit.undo") && poseStepNext(true)) ||
         (def.id == QLatin1String("edit.redo") && poseStepNext(false));
}

void MainWindow::followDragWarning() {
  if (!m_dragWarning || dragWarningAvailable(*m_dragWarning)) {
    return;
  }
  // The drag is no longer the design's last change, or the posed
  // components moved since: its message and button go (the history keeps
  // the message).
  const DragWarning offered = *std::exchange(m_dragWarning, std::nullopt);
  if (m_messages != nullptr) {
    m_messages->withdraw(offered.text);
  }
  if (m_statusLabel != nullptr && m_statusLabel->text() == offered.text) {
    clearStatusLine();
  } else if (m_statusButtonRun && m_statusActionButton != nullptr && m_statusActionButton->isVisibleTo(this) &&
             m_statusActionButton->toolTip() == offered.tooltip) {
    // The Docked line's text replaced without its button: the button goes
    // all the same (as Cancel Sketch's Redo, followCanceledSketchRedo).
    hideStatusActionButtons();
  }
  qDebug().noquote() << QStringLiteral("Drag warning withdrawn: %1").arg(logname::text(offered.text));
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// Animate Joint

namespace {

// A back-and-forth animation's sweep (mitcad#1790): kAnimationFrames steps
// from the low end to the high one, both ends included.
QVector<double> sweepOf(double low, double high) {
  QVector<double> frames;
  for (int i = 0; i < kAnimationFrames; ++i) {
    frames.append(low + (high - low) * i / kAnimationFrames);
  }
  frames.append(high); // the end itself: a limit is not passed by rounding
  return frames;
}

// The sweep's frame nearest to `value`.
int nearestFrame(const QVector<double>& frames, double value) {
  int best = 0;
  for (int i = 1; i < frames.size(); ++i) {
    if (std::abs(frames.at(i) - value) < std::abs(frames.at(best) - value)) {
      best = i;
    }
  }
  return best;
}

} // namespace

void MainWindow::animateSelectedJoint() {
  // Animate Joint again stops the one that plays (mitcad#1790).
  if (m_animation) {
    stopAnimation(QStringLiteral("Animate Joint again"));
    return;
  }
  QString uid;
  for (const QString& selected : m_controller->timeline()->selectedFeatures()) {
    if (!m_snapshot.joint(selected).value(QStringLiteral("motions")).toArray().isEmpty()) {
      uid = selected;
    }
  }
  if (uid.isEmpty()) {
    int newest = -1;
    for (const QJsonValue& value : m_snapshot.joints.value(QStringLiteral("joints")).toArray()) {
      const QJsonObject joint = value.toObject();
      const QString candidate = joint.value(QStringLiteral("uid")).toString();
      if (!joint.value(QStringLiteral("motions")).toArray().isEmpty() && candidate.mid(1).toInt() > newest) {
        newest = candidate.mid(1).toInt();
        uid = candidate;
      }
    }
  }
  if (uid.isEmpty()) {
    showStatus(tr("No joint has a free motion to animate."), NoticeLevel::Error);
    return;
  }
  // An agent's ui_command plays it once: an animation that plays holds
  // the design's other requests back.
  startJointAnimation(uid, QString(), m_mcpRequestActive);
}

void MainWindow::animateJoint(const QString& uid, const QString& occurrence) {
  // The browser's Animate on the joint that plays stops it; on another
  // joint (or the same one in another flexible occurrence), that one plays
  // instead.
  if (m_animation) {
    const bool same = m_animation->uid == uid && m_animation->occurrence == occurrence;
    const bool posing = m_animation->posing;
    stopAnimation(same ? QStringLiteral("Animate again") : QStringLiteral("another joint animated"));
    if (same) {
      return;
    }
    if (posing && modelBusy()) {
      // Once the job that solved the other one's frames has ended.
      whenIdle(this, [this, uid, occurrence, once = m_mcpRequestActive] { startJointAnimation(uid, occurrence, once); });
      return;
    }
  }
  startJointAnimation(uid, occurrence, m_mcpRequestActive);
}

void MainWindow::startJointAnimation(const QString& uid, const QString& occurrence, bool once) {
  if (m_animation || !canChangeModel() || modelBusy()) {
    return;
  }
  // The animation's frames are previews, as a study's playback's.
  if (m_motionStudy) {
    m_motionStudy->close();
  }
  const QJsonObject joint = m_snapshot.joint(uid);
  const QJsonArray motions = joint.value(QStringLiteral("motions")).toArray();
  if (motions.isEmpty()) {
    return;
  }
  JointAnimation animation;
  animation.uid = uid;
  animation.name = joint.value(QStringLiteral("name")).toString();
  animation.motion = motions.first().toString();
  animation.occurrence = occurrence;
  animation.once = once;
  try {
    animation.def = queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
                        .value(QStringLiteral("def"))
                        .toObject();
  } catch (const std::exception& e) {
    showStatus(errorText(e), NoticeLevel::Error);
    return;
  }
  const QString& motion = animation.motion;
  const bool turn = motion.startsWith(QLatin1Char('r'));
  animation.turn = turn;
  QJsonValue at = joint.value(QStringLiteral("values")).toObject().value(motion);
  // Inside a flexible occurrence (mitcad#1805): where the joint is for it,
  // from the `joints` query's `flexible` entries.
  QString in;
  if (!occurrence.isEmpty()) {
    const QString last = occurrence.section(QLatin1Char('/'), -1);
    in = last;
    for (const QJsonValue& value : m_snapshot.joints.value(QStringLiteral("flexible")).toArray()) {
      const QJsonObject flexible = value.toObject();
      if (flexible.value(QStringLiteral("occurrence")).toString() == last) {
        in = flexible.value(QStringLiteral("name")).toString();
        at = flexible.value(QStringLiteral("values")).toObject().value(uid).toObject().value(motion);
      }
    }
  }
  const double start =
      at.isDouble() ? at.toDouble() : joint.value(QStringLiteral("position")).toObject().value(motion).toDouble();
  const QJsonObject limit = joint.value(QStringLiteral("limits")).toObject().value(motion).toObject();
  const bool limited = limit.contains(QStringLiteral("min")) && limit.contains(QStringLiteral("max"));
  // Through its limits, else a full turn from where it is or a slide of
  // kFreeSlide either way.
  const double low = limited ? limit.value(QStringLiteral("min")).toDouble() : turn ? start : start - kFreeSlide;
  const double high =
      limited ? limit.value(QStringLiteral("max")).toDouble() : turn ? start + 2.0 * kPi : start + kFreeSlide;
  if (once && turn && !limited) {
    // Once round from where it is.
    for (int i = 1; i <= kAnimationFrames; ++i) {
      animation.frames.append(start + 2.0 * kPi * i / kAnimationFrames);
    }
  } else if (once) {
    // To one end, to the other and back, at an even pace.
    const double from = std::clamp(start, low, high);
    const double up = high - from;
    const double across = high - low;
    const double length = up + across + (from - low);
    for (int i = 1; i <= kAnimationFrames; ++i) {
      const double along = length * i / kAnimationFrames;
      const double value = along <= up            ? from + along
                           : along <= up + across ? high - (along - up)
                                                  : low + (along - up - across);
      animation.frames.append(std::clamp(value, low, high));
    }
  } else {
    // Back and forth between the ends without end (mitcad#1790), from the
    // frame nearest to where it is, towards the high end first.
    animation.frames = sweepOf(low, high);
    animation.index = nearestFrame(animation.frames, std::clamp(start, std::min(low, high), std::max(low, high)));
    animation.direction = animation.index == kAnimationFrames ? -1 : 1;
  }
  animation.bodies = OcctViewer::BodyPoses(m_viewer->shownBodies());
  animation.start = start;
  animation.shownValue = start;
  animation.selection = m_controller->timeline()->selectedFeatures();
  try {
    animation.revision = documentRevision();
  } catch (const std::exception&) {
    animation.revision = -1;
  }
  animation.in = in;
  animation.low = low;
  animation.high = high;
  animation.posing = true;
  animation.serial = ++m_animationSerial;
  animation.clock.start();
  m_animation = std::move(animation);
  askAnimationPoses();
}

// Every frame's placements at once, from the joint solver as a drag
// (mitcad#1701): nothing recomputed or meshed per frame. Solved in a job
// (mitcad#7018): the window answers meanwhile, and the animation's clock
// starts with the answer.
void MainWindow::askAnimationPoses() {
  if (!m_animation || !m_animation->posing) {
    return;
  }
  if (const QString why = animationStops(); !why.isEmpty()) {
    stopAnimation(why);
    return;
  }
  QJsonArray values;
  for (const double value : std::as_const(m_animation->frames)) {
    values.append(value);
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("joint_poses")},
                      {QStringLiteral("joint"), m_animation->uid},
                      {QStringLiteral("motion"), m_animation->motion},
                      {QStringLiteral("values"), values}};
  if (!m_animation->occurrence.isEmpty()) {
    request.insert(QStringLiteral("occurrence"), m_animation->occurrence);
  }
  const quint64 serial = m_animation->serial;
  const auto again = [this, serial] {
    whenIdle(this, [this, serial] {
      if (m_animation && m_animation->serial == serial) {
        askAnimationPoses();
      }
    });
  };
  const bool started =
      queryInJob(animationPosesJob(), request, this,
                 [this, serial, again](const QJsonObject& answer, bool cancelled, const QString& error) {
                   if (!m_animation || m_animation->serial != serial) {
                     return; // stopped meanwhile
                   }
                   if (cancelled) {
                     again(); // it gave way to another read of the model
                     return;
                   }
                   animationPosesAnswered(answer, error);
                 });
  if (!started) {
    again(); // another job holds the model
  }
}

QString MainWindow::animationPosesJob() { return QStringLiteral("animate joint"); }

void MainWindow::animationPosesAnswered(const QJsonObject& answer, const QString& error) {
  if (const QString why = animationStops(); !why.isEmpty()) {
    stopAnimation(why);
    return;
  }
  JointAnimation& animation = *m_animation;
  // Where only a recompute shows the motion (contact sets), each frame is a
  // preview.
  QString previewsWhy = error;
  if (previewsWhy.isEmpty()) {
    const QJsonArray frames = answer.value(QStringLiteral("frames")).toArray();
    if (frames.size() == animation.frames.size()) {
      for (const QJsonValue& frame : frames) {
        animation.poses.append(frame.toObject().value(QStringLiteral("placements")).toArray());
      }
    } else {
      previewsWhy = QStringLiteral("%1 frames answered").arg(frames.size());
    }
  }
  if (!previewsWhy.isEmpty() && !animation.occurrence.isEmpty()) {
    // A preview drives the joint's own motion: inside a flexible
    // occurrence only the joint solver's frames show it.
    const QString name = animation.name;
    const QString in = animation.in;
    m_animation.reset();
    showStatus(tr("%1 cannot be animated in %2: %3").arg(name, in, previewsWhy), NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("Animation of %1 in %2 refused: %3")
                              .arg(name, in, logname::text(previewsWhy));
    return;
  }
  // The motion, and inside a flexible occurrence where it moves.
  const bool turn = animation.turn;
  const QString what =
      animation.in.isEmpty() ? animation.motion : QStringLiteral("%1 in %2").arg(animation.motion, animation.in);
  const QString how = previewsWhy.isEmpty() ? QStringLiteral("frames by the joint solver")
                                            : QStringLiteral("frames as previews: %1").arg(previewsWhy);
  if (animation.once) {
    qDebug().noquote() << QStringLiteral("Animating %1 %2: %3 frames from %4 to %5 in %6 ms, %7")
                              .arg(animation.name, what)
                              .arg(animation.frames.size())
                              .arg(motionValue(turn, animation.start), motionValue(turn, animation.frames.last()))
                              .arg(animation.frames.size() * kFrameMs)
                              .arg(how);
  } else {
    qDebug().noquote() << QStringLiteral("Animating %1 %2: back and forth from %3 to %4, %5 frames a pass in %6 ms, "
                                         "from %7, %8")
                              .arg(animation.name, what, motionValue(turn, animation.low),
                                   motionValue(turn, animation.high))
                              .arg(kAnimationFrames)
                              .arg(kAnimationFrames * kFrameMs)
                              .arg(motionValue(turn, animation.frames.at(animation.index)), how);
  }
  animation.posing = false;
  animation.clock.start();
  scheduleAnimationFrame(kFrameMs);
}

void MainWindow::animatePanelMotion(const PanelMotion& motion) {
  if (m_animation) {
    // Animate again stops it (mitcad#1790).
    const bool again = m_animation->panel.has_value();
    stopAnimation(again ? QStringLiteral("Animate again") : QStringLiteral("a panel's motion animated"));
    if (again) {
      return;
    }
  }
  if (!m_session || modelBusy()) {
    return;
  }
  const CommandContext& context = model();
  const Built built = m_session->def().build(m_session->state(), context);
  if (!built.error.isEmpty() || built.def.isEmpty()) {
    showStatus(built.error.isEmpty() ? tr("Complete the panel's inputs to animate its motion.") : built.error,
               NoticeLevel::Hint);
    qDebug().noquote() << QStringLiteral("Animate %1: no definition to preview: %2")
                              .arg(motion.label, logname::text(built.error));
    return;
  }
  if (!motion.at || !std::isfinite(motion.low) || !std::isfinite(motion.high) || !(motion.high > motion.low)) {
    qDebug().noquote() << QStringLiteral("Animate %1: no range to play").arg(motion.label);
    return;
  }
  JointAnimation animation;
  animation.name = motion.label;
  animation.motion = motion.motion;
  animation.turn = motion.turn;
  animation.def = built.def;
  animation.frames = sweepOf(motion.low, motion.high);
  animation.start = std::clamp(std::isfinite(motion.start) ? motion.start : motion.low, motion.low, motion.high);
  animation.shownValue = animation.start;
  animation.index = nearestFrame(animation.frames, animation.start);
  animation.direction = animation.index == kAnimationFrames ? -1 : 1;
  animation.session = m_session.data();
  animation.inputs = motion.inputs ? motion.inputs(m_session->state(), context) : QByteArray();
  animation.focused = m_session->focusedValue();
  animation.panel = motion;
  // The panel waits while it plays: its preview and handles go, and come
  // back as they were when it stops. The design drawn in the preview's
  // place is a pose of the playback: View › Turntable turns on
  // (mitcad#3568).
  {
    const OcctViewer::PlaybackPoses poses(*m_viewer);
    m_session->suspend(QStringLiteral("while its motion is animated"));
  }
  animation.bodies = OcctViewer::BodyPoses(m_viewer->shownBodies());
  qDebug().noquote() << QStringLiteral("Animating %1 %2 in its panel: back and forth from %3 to %4, %5 frames a pass in "
                                       "%6 ms, from %7, frames as previews")
                            .arg(animation.name, animation.motion, motionValue(motion.turn, motion.low),
                                 motionValue(motion.turn, motion.high))
                            .arg(kAnimationFrames)
                            .arg(kAnimationFrames * kFrameMs)
                            .arg(motionValue(motion.turn, animation.frames.at(animation.index)));
  animation.clock.start();
  m_animation = std::move(animation);
  scheduleAnimationFrame(kFrameMs);
}

void MainWindow::scheduleAnimationFrame(qint64 wait) {
  // A plain timer, not the tests' sync (TestSync): an animation that plays
  // until stopped would hold every step of a UI test back.
  if (m_animationTimer == nullptr) {
    m_animationTimer = new QTimer(this);
    m_animationTimer->setSingleShot(true);
    connect(m_animationTimer, &QTimer::timeout, this, [this] { animationFrame(); });
  }
  m_animationTimer->start(static_cast<int>(std::clamp<qint64>(wait, 1, kFrameMs)));
}

QString MainWindow::animationStops() const {
  const JointAnimation& animation = *m_animation;
  if (animation.panel) {
    // The panel's own end: OK, Cancel.
    if (animation.session.isNull() || m_session.data() != animation.session.data()) {
      return QStringLiteral("the panel closed");
    }
    return QString();
  }
  if (m_mode != Mode::Idle || m_session) {
    return QStringLiteral("a command started");
  }
  if (!animation.once && m_controller->timeline()->selectedFeatures() != animation.selection) {
    return QStringLiteral("the selection changed");
  }
  return QString();
}

void MainWindow::animationFrame() {
  if (!m_animation || m_animation->posing) {
    return;
  }
  if (const QString why = animationStops(); !why.isEmpty()) {
    stopAnimation(why);
    return;
  }
  if (modelBusy()) {
    // A job computes the model: the frame due when it has ended.
    scheduleAnimationFrame(kFrameMs);
    return;
  }
  if (m_animation->panel) {
    // An input changed: the panel previews it again.
    if (m_animation->panel->inputs &&
        m_animation->panel->inputs(m_session->state(), model()) != m_animation->inputs) {
      stopAnimation(QStringLiteral("an input changed"));
      return;
    }
    // A value field the preview shows the motion at took the keyboard (a
    // joint's Minimum, Maximum or Rest Value, mitcad#5096): the panel
    // previews it there, as after a change.
    if (m_session->focusedValue() != m_animation->focused) {
      m_animation->focused = m_session->focusedValue();
      if (!m_session->previewFocus().isEmpty()) {
        stopAnimation(QStringLiteral("a limit field took the keyboard"));
        return;
      }
    }
  } else if (!m_animation->once && m_animation->revision >= 0) {
    // An edit (Undo, a parameter) changed the design.
    qint64 revision = m_animation->revision;
    try {
      revision = documentRevision();
    } catch (const std::exception&) {
      revision = m_animation->revision;
    }
    if (revision != m_animation->revision) {
      stopAnimation(QStringLiteral("the design changed"));
      return;
    }
  }
  // Frame i (from 1) is due i * kFrameMs after the start (mitcad#1701): the
  // one due now is shown, those behind it skipped, so the animation takes
  // its time on any machine.
  const int count = static_cast<int>(m_animation->frames.size());
  const qint64 elapsed = m_animation->clock.elapsed();
  const qint64 due = elapsed / kFrameMs;
  if (due <= m_animation->steps) {
    scheduleAnimationFrame((m_animation->steps + 1) * kFrameMs - elapsed);
    return;
  }
  const qint64 advance = due - m_animation->steps;
  m_animation->steps = due;
  if (m_animation->once) {
    m_animation->index = static_cast<int>(std::min<qint64>(count - 1, due - 1));
  } else {
    // Back and forth (mitcad#1790): a step per frame time, turning at each
    // end, where a pass ends.
    for (qint64 step = 0; step < advance; ++step) {
      int next = m_animation->index + m_animation->direction;
      if (next < 0 || next >= count) {
        m_animation->direction = -m_animation->direction;
        next = m_animation->index + m_animation->direction;
      }
      m_animation->index = std::clamp(next, 0, count - 1);
      const bool end = (m_animation->direction > 0 && m_animation->index == count - 1) ||
                       (m_animation->direction < 0 && m_animation->index == 0);
      if (end) {
        animationPassEnded(m_animation->frames.at(m_animation->index), QString());
        m_animation->direction = -m_animation->direction;
      }
    }
  }
  const int index = m_animation->index;
  const double value = m_animation->frames.at(index);
  QJsonObject report;
  if (!m_animation->poses.isEmpty()) {
    // The joint solver's placements, worked out when it began: the shown
    // meshes moved, nothing computed.
    report.insert(QStringLiteral("placements"), m_animation->poses.at(index));
  } else {
    QJsonObject command;
    if (m_animation->panel) {
      // The panel's feature with its motion there (mitcad#1790), as the
      // panel previews it: an edit computed as the feature it edits.
      const QJsonObject def = m_animation->panel->at(m_animation->def, value);
      // An edit's frames with the joints after it holding (mitcad#1860).
      command = m_session->isEditing() ? m_session->editPreviewCommand(def)
                                       : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_feature")},
                                                     {QStringLiteral("def"), def}};
    } else {
      // The joint driven to the frame's value from the value shown before,
      // previewed: a contact set stops it where the bodies touch
      // (mitcad#454).
      command = {{QStringLiteral("cmd"), QStringLiteral("drive_joint")},
                 {QStringLiteral("joint"), m_animation->uid},
                 {QStringLiteral("values"), QJsonObject{{m_animation->motion, value}}},
                 {QStringLiteral("from"), QJsonObject{{m_animation->motion, m_animation->shownValue}}}};
    }
    try {
      report = modelPreview(compactJson(command), tr("Animate %1").arg(m_animation->name));
    } catch (const std::exception& e) {
      stopAnimation(errorText(e));
      return;
    }
    if (!m_animation) {
      return; // stopped while the preview computed
    }
    ++m_animation->previews;
    if (report.value(QStringLiteral("status")).toString() != QStringLiteral("ok")) {
      const QString error = userText(report.value(QStringLiteral("error")).toString());
      if (m_animation->panel) {
        showStatus(tr("Could not animate the motion: %1").arg(error), NoticeLevel::Error);
      }
      stopAnimation(error);
      return;
    }
  }
  // A frame of the playback: View › Turntable turns on (mitcad#3568).
  showPreviewPlacements(report, m_animation->bodies, OcctViewer::BodiesUpdate::PlaybackPose);
  ++m_animation->shown;
  ++m_animation->passShown;
  m_animation->last = index;
  m_animation->shownValue = value;
  const QJsonObject contact = report.value(QStringLiteral("contact")).toObject();
  if (!contact.isEmpty() && !m_animation->panel) {
    const double at = report.value(QStringLiteral("values"))
                          .toObject()
                          .value(m_animation->uid)
                          .toObject()
                          .value(m_animation->motion)
                          .toDouble(value);
    const QString text = contactText(contact);
    if (m_animation->once) {
      // Shown where it touches; one pass ends there.
      showStatus(tr("%1 stopped at contact: %2").arg(m_animation->name, text), NoticeLevel::Information);
      const QString name = m_animation->name;
      const QString motion = m_animation->motion;
      const bool turn = m_animation->turn;
      m_animation.reset();
      qDebug().noquote() << QStringLiteral("Animation of %1 stopped by contact at %2 %3: %4")
                                .arg(name, motion, motionValue(turn, at), text);
      // The contact shown for a moment, then the design as it is.
      TestSync::singleShot(600, this, [this] {
        if (!m_animation && !modelBusy()) {
          clearModelPreview();
          if (m_mode == Mode::Idle) {
            m_viewer->setBodies(poseBackBodies(), OcctViewer::BodiesUpdate::PlaybackPose);
          }
        }
      });
      return;
    }
    // Back and forth (mitcad#1790): the contact turns it back, so that the
    // stop shows on every pass; the status bar says where once.
    m_animation->shownValue = at;
    if (!m_animation->contactSaid) {
      m_animation->contactSaid = true;
      showStatus(tr("%1 turns back at contact: %2").arg(m_animation->name, text), NoticeLevel::Information);
      qDebug().noquote() << QStringLiteral("Animation of %1 turned back by contact at %2 %3: %4")
                                .arg(m_animation->name, m_animation->motion,
                                     motionValue(m_animation->turn, at), text);
    }
    animationPassEnded(at, QStringLiteral("contact"));
    // From the sweep's frame on the near side of the contact, back.
    const QVector<double>& frames = m_animation->frames;
    int nearSide = m_animation->direction > 0 ? 0 : count - 1;
    for (int i = 0; i < count; ++i) {
      if (m_animation->direction > 0 && frames.at(i) <= at) {
        nearSide = i;
      } else if (m_animation->direction < 0 && frames.at(i) >= at) {
        nearSide = i;
        break;
      }
    }
    m_animation->index = nearSide;
    m_animation->direction = -m_animation->direction;
  }
  if (!m_animation->once || index < count - 1) {
    // The next frame when its time comes.
    scheduleAnimationFrame((m_animation->steps + 1) * kFrameMs - m_animation->clock.elapsed());
  } else {
    stopAnimation(QString());
  }
}

void MainWindow::animationPassEnded(double value, const QString& why) {
  if (!m_animation) {
    return;
  }
  // Each pass for the log (mitcad#1790): its way, where it turned and the
  // frames shown in it.
  ++m_animation->passes;
  qDebug().noquote() << QStringLiteral("Animation of %1: pass %2 %3 to %4%5, %6 frames shown")
                            .arg(m_animation->name)
                            .arg(m_animation->passes)
                            .arg(m_animation->direction > 0 ? QStringLiteral("up") : QStringLiteral("down"),
                                 motionValue(m_animation->turn, value),
                                 why.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(why))
                            .arg(m_animation->passShown);
  m_animation->passShown = 0;
}

void MainWindow::stopAnimation(const QString& why) {
  if (!m_animation) {
    return;
  }
  const QString name = m_animation->name;
  if (m_animation->posing) {
    // Nothing was shown yet: only its frames' job ends (mitcad#7018).
    m_animation.reset();
    if (m_documentSession->busy() && m_documentSession->jobLabel() == animationPosesJob()) {
      m_documentSession->cancelJob();
    }
    qDebug().noquote() << QStringLiteral("Animation of %1 stopped: %2 (before its first frame)")
                              .arg(name, logname::text(why));
    return;
  }
  const bool panel = m_animation->panel.has_value();
  const QPointer<CommandSession> session = m_animation->session;
  // Each animation's frames and time (mitcad#1701): the frames it has, how
  // long it took against the time it is meant to take, the frames shown
  // (those behind the clock skipped) and those computed as previews; back
  // and forth (mitcad#1790), its passes and the frame times passed.
  const QString done =
      m_animation->once
          ? QStringLiteral("%1 frames in %2 ms (intended %3 ms): %4 shown, %5 previews")
                .arg(m_animation->frames.size())
                .arg(m_animation->clock.elapsed())
                .arg(m_animation->frames.size() * kFrameMs)
                .arg(m_animation->shown)
                .arg(m_animation->previews)
          : QStringLiteral("%1 passes; %2 frames in %3 ms (intended %4 ms): %5 shown, %6 previews")
                .arg(m_animation->passes)
                .arg(m_animation->steps)
                .arg(m_animation->clock.elapsed())
                .arg(m_animation->steps * kFrameMs)
                .arg(m_animation->shown)
                .arg(m_animation->previews);
  m_animation.reset();
  if (m_animationTimer != nullptr) {
    m_animationTimer->stop();
  }
  if (!modelBusy()) {
    clearModelPreview();
    if (!panel && m_mode == Mode::Idle) {
      // The design as it is: the pose it had, back after the playback;
      // View › Turntable turns on (mitcad#3568); the nested copies too
      // (mitcad#3758).
      m_viewer->setBodies(poseBackBodies(), OcctViewer::BodiesUpdate::PlaybackPose);
    }
  }
  qDebug().noquote() << (why.isEmpty() ? QStringLiteral("Animated %1: %2").arg(name, done)
                                       : QStringLiteral("Animation of %1 stopped: %2 (%3)").arg(name, logname::text(why), done));
  // A panel's: its preview and handles again, as it was.
  if (panel && !session.isNull() && m_session.data() == session.data()) {
    session->resumeAfterPlayback(); // its pose back: View › Turntable turns on (mitcad#3568)
  }
}

} // namespace mitcad
