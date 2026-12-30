// SPDX-License-Identifier: MIT
#include "Selection.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMap>
#include <QRegularExpression>
#include <QSet>
#include <QStringList>
#include <QVector>

#include "../browser/DocumentSnapshot.hpp"
#include "LengthUnits.hpp"
#include "ModelMessages.hpp"
#include "../view/OriginPlaneNames.hpp"

namespace mitcad {

namespace {

// A measured value of `power` (1 a length in mm, 2 an area in mm², 3 a
// volume in mm³) in the design's length unit (mitcad#2787) with its unit,
// "1 in", "6.28319 in", "2 in²": the conversion Measure uses
// (lengthUnitSize), six significant digits as the card always showed, so
// that a tiny value stays told from zero. An empty or unknown unit is mm.
// The number alone ("6.28319") and the unit alone ("in", "in²").
QString measuredNumber(double value, int power, const QString& unit) {
  const double size = lengthUnitSize(unit); // 1: mm, an empty or unknown unit
  return QString::number(size == 1.0 ? value : value / std::pow(size, power), 'g', 6);
}

QString measuredUnit(int power, const QString& unit) {
  QString text = lengthUnitSize(unit) == 1.0 ? QStringLiteral("mm") : unit;
  if (power == 2) {
    text += QChar(0x00B2);
  } else if (power == 3) {
    text += QChar(0x00B3);
  }
  return text;
}

QString measuredInUnit(double value, int power, const QString& unit) {
  return measuredNumber(value, power, unit) + QLatin1Char(' ') + measuredUnit(power, unit);
}

} // namespace

QString selectionOwnerText(const SelectionItem& item, const DocumentSnapshot& snapshot, bool component,
                           bool body) {
  if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge &&
      item.kind != SelectKind::Vertex && item.kind != SelectKind::Body) {
    return {};
  }
  QStringList lines;
  if (component && !item.occurrence.isEmpty()) {
    QStringList names;
    // What the occurrence's row says of it being machined by cuts made in
    // an assembly (mitcad#2131), when the whole path is in the snapshot.
    QString machined;
    const QVector<DocumentSnapshot::Occurrence>* level = &snapshot.occurrences;
    for (const QString& uid : item.occurrence.split(QLatin1Char('/'))) {
      const auto found = std::find_if(level->cbegin(), level->cend(), [&](const auto& occurrence) {
        return occurrence.uid == uid;
      });
      // A level not in the snapshot ends the path: never its uid
      // (mitcad#1741).
      if (found == level->cend() || found->name.isEmpty()) {
        machined.clear();
        break;
      }
      names << found->name;
      machined = found->machinedNote;
      level = &found->children;
    }
    if (!names.isEmpty()) {
      lines << QCoreApplication::translate("Selection", "Component: %1")
                   .arg(names.join(QStringLiteral(" › ")).toHtmlEscaped());
    }
    if (!machined.isEmpty()) {
      lines << modelMessage(machined).toHtmlEscaped();
    }
  }
  if (!body) {
    return lines.join(QStringLiteral("<br>"));
  }
  // A body not in the snapshot (yet) is named by its kind, never by its uid.
  const auto named = snapshot.bodies.constFind(item.owner);
  if (named != snapshot.bodies.cend() && !named->name.isEmpty()) {
    lines << QCoreApplication::translate("Selection", "Body: %1").arg(named->name.toHtmlEscaped());
  } else {
    lines << QCoreApplication::translate("Selection", "Body");
  }
  return lines.join(QStringLiteral("<br>"));
}

QString pickListText(const SelectionItem& item, const DocumentSnapshot& snapshot) {
  QString kind = SelectionItem::kindText(item.kind);
  if (!kind.isEmpty()) {
    kind[0] = kind[0].toUpper();
  }
  QStringList parts;
  // The occurrence that places it, by its names from the root; a level
  // not in the snapshot ends the path (never its uid).
  if (!item.occurrence.isEmpty()) {
    QStringList names;
    const QVector<DocumentSnapshot::Occurrence>* level = &snapshot.occurrences;
    for (const QString& uid : item.occurrence.split(QLatin1Char('/'))) {
      const auto found = std::find_if(level->cbegin(), level->cend(), [&](const auto& occurrence) {
        return occurrence.uid == uid;
      });
      if (found == level->cend() || found->name.isEmpty()) {
        break;
      }
      names << found->name;
      level = &found->children;
    }
    if (!names.isEmpty()) {
      parts << names.join(QStringLiteral(" › "));
    }
  }
  const auto bodyName = [&]() -> QString {
    const auto body = snapshot.bodies.constFind(item.owner);
    return body == snapshot.bodies.cend() ? QString() : body->name;
  };
  const auto featureName = [&]() -> QString {
    const DocumentSnapshot::Feature* feature = snapshot.feature(item.owner);
    return feature == nullptr ? QString() : feature->shownName(); // a mount frame's in words (mitcad#7050)
  };
  const auto add = [&parts](const QString& name) {
    if (!name.isEmpty()) {
      parts << name;
    }
  };
  switch (item.kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
    add(bodyName());
    parts << kind;
    break;
  case SelectKind::Body: {
    const QString name = bodyName();
    parts << (name.isEmpty() ? kind : name);
    break;
  }
  case SelectKind::Profile:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::SketchConstraint:
  case SelectKind::SketchDimension:
    add(featureName());
    parts << kind;
    break;
  case SelectKind::Plane:
  case SelectKind::Axis:
  case SelectKind::Point: {
    // The origin's planes, axes and point as the Browser names them.
    static const QStringList origin = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                       QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z")};
    if (item.owner == QStringLiteral("origin")) {
      parts << QCoreApplication::translate("Selection", "Origin");
    } else if (origin.contains(item.owner)) {
      // A plane by the name Preferences gives it (mitcad#3284).
      parts << QCoreApplication::translate("Selection", "Origin")
            << originPlaneLabel(item.owner, item.owner.toUpper());
    } else {
      const QString name = featureName();
      parts << (name.isEmpty() ? kind : name);
    }
    break;
  }
  case SelectKind::Component:
    // An occurrence is named by its path above; else its component.
    if (parts.isEmpty()) {
      const auto component = std::find_if(snapshot.components.cbegin(), snapshot.components.cend(),
                                           [&](const auto& one) { return one.uid == item.owner; });
      parts << (component == snapshot.components.cend() || component->name.isEmpty() ? kind : component->name);
    }
    break;
  case SelectKind::Sketch:
  case SelectKind::Feature: {
    const QString name = featureName();
    parts << (name.isEmpty() ? kind : name);
    break;
  }
  case SelectKind::None:
    parts << kind;
    break;
  }
  return parts.join(QStringLiteral(": "));
}

namespace {

// The names of the occurrences of `path` ("O1/O4") from the root; a level
// not in the snapshot ends them (never its uid, mitcad#1741).
QStringList occurrenceNames(const QString& path, const DocumentSnapshot& snapshot) {
  QStringList names;
  const QVector<DocumentSnapshot::Occurrence>* level = &snapshot.occurrences;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    const auto found = std::find_if(level->cbegin(), level->cend(),
                                    [&](const auto& occurrence) { return occurrence.uid == uid; });
    if (found == level->cend() || found->name.isEmpty()) {
      break;
    }
    names << found->name;
    level = &found->children;
  }
  return names;
}

// A component's name as the snapshot has it, empty when it has none (never
// its uid).
QString knownComponentName(const QString& uid, const DocumentSnapshot& snapshot) {
  const DocumentSnapshot::Component* component = snapshot.component(uid);
  return component == nullptr ? QString() : shownComponentName(component->uid, component->name);
}

// The plane of a coordinate system a sketch's own frame lies on
// (mitcad#5469): "YZ" for x along the frame's Y and y along its Z, "XZ" for
// x along its X and y along its Z (Create Sketch on the triad's X or Y
// line); empty for any other frame and for none (the frame's XY).
QString coordinateSystemPlaneName(const QJsonObject& frame) {
  const auto along = [&frame](const char* key, double x, double y, double z) {
    const QJsonArray axis = frame.value(QLatin1String(key)).toArray();
    const double want[3] = {x, y, z};
    if (axis.size() != 3) {
      return false;
    }
    for (int i = 0; i < 3; ++i) {
      if (std::abs(axis.at(i).toDouble() - want[i]) > 1e-9) {
        return false;
      }
    }
    return true;
  };
  if (!along("y_axis", 0.0, 0.0, 1.0)) {
    return {};
  }
  if (along("x_axis", 0.0, 1.0, 0.0)) {
    return QStringLiteral("YZ");
  }
  if (along("x_axis", 1.0, 0.0, 0.0)) {
    return QStringLiteral("XZ");
  }
  return {};
}

// Whether a placement value's text is a zero ("0", "0 mm", "-0 deg").
bool zeroText(const QString& text) {
  bool number = false;
  const double value = text.section(QLatin1Char(' '), 0, 0).toDouble(&number);
  return number && value == 0.0;
}

} // namespace

SketchPlaneText sketchPlaneText(const QJsonObject& definition, const QString& sketchUid,
                                const DocumentSnapshot& snapshot,
                                const std::function<QString(const QJsonValue&)>& valueText) {
  const DocumentSnapshot::Feature* sketch = snapshot.feature(sketchUid);
  const QString type = definition.value(QStringLiteral("type")).toString(sketch == nullptr ? QString() : sketch->type);
  // A 3D sketch has no plane (mitcad#1524).
  if (type != QLatin1String("sketch")) {
    return {};
  }
  const QString ownComponent = sketch == nullptr ? QString() : sketch->component;
  // Another component's plane or face (mitcad#100): where it was picked.
  const QJsonObject link = definition.value(QStringLiteral("plane_link")).toObject();
  const bool linked = link.contains(QStringLiteral("source"));
  const QString source = link.value(QStringLiteral("source")).toString();
  const QString sourceComponent = linked ? snapshot.occurrenceComponent(source) : ownComponent;
  // " in Group:1 › Bracket:1" for geometry of another component than the
  // sketch's (its occurrences' names, else its component's name).
  const auto elsewhere = [&](const QString& component) -> QString {
    if (component.isEmpty() || component == ownComponent) {
      return {};
    }
    QString where = linked ? occurrenceNames(source, snapshot).join(QStringLiteral(" › ")) : QString();
    if (where.isEmpty()) {
      where = knownComponentName(component, snapshot);
    }
    return where.isEmpty() ? QString() : QCoreApplication::translate("Selection", " in %1").arg(where);
  };

  SketchPlaneText result;
  QString on;
  bool developed = false;
  const QJsonValue plane = definition.value(QStringLiteral("plane"));
  const QString planeId = plane.isUndefined() || plane.isNull() ? QStringLiteral("xy") : plane.toString();
  static const QStringList originPlanes = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz")};
  if (plane.isObject()) {
    const QJsonObject face = plane.toObject();
    developed = face.contains(QStringLiteral("developed"));
    const QString bodyUid = face.value(QStringLiteral("body")).toString();
    // The body by its name; else the feature that made it (a body a later
    // feature consumed is not in the snapshot at the marker); a body whose
    // feature is gone too is a face that is gone.
    const auto body = snapshot.bodies.constFind(bodyUid);
    const QString maker = bodyUid.isEmpty()
                              ? face.value(QStringLiteral("face")).toString().section(QLatin1Char(':'), 0, 0)
                              : bodyUid.section(QLatin1Char('.'), 0, 0);
    const DocumentSnapshot::Feature* made = maker.isEmpty() ? nullptr : snapshot.feature(maker);
    QString owner;
    QString ownerComponent = sourceComponent;
    if (body != snapshot.bodies.cend() && !body->name.isEmpty()) {
      owner = body->name;
      ownerComponent = body->component.isEmpty() ? sourceComponent : body->component;
    } else if (made != nullptr && !made->name.isEmpty()) {
      owner = made->name;
      ownerComponent = made->component.isEmpty() ? sourceComponent : made->component;
    }
    if (owner.isEmpty()) {
      result.lost = true;
      on = developed ? QCoreApplication::translate("Selection", "a curved face that is gone")
                     : QCoreApplication::translate("Selection", "a face that is gone");
    } else {
      on = (developed ? QCoreApplication::translate("Selection", "a curved face of %1")
                      : QCoreApplication::translate("Selection", "a face of %1"))
               .arg(owner) +
           elsewhere(ownerComponent);
    }
  } else if (originPlanes.contains(planeId)) {
    // The plane by the name Preferences gives it (mitcad#3284), of the
    // origin of the component it is in: the root's "Origin".
    const QString name = originPlaneLabel(planeId, planeId.toUpper());
    QString component;
    const QString originComponent = linked ? sourceComponent : ownComponent;
    // The root component ("C0", the snapshot's first) has the Origin.
    const bool root = originComponent.isEmpty() || originComponent == QLatin1String("C0") ||
                      (!snapshot.components.isEmpty() && snapshot.components.first().uid == originComponent);
    if (!root) {
      const QStringList names =
          occurrenceNames(linked ? source : snapshot.firstOccurrence(originComponent), snapshot);
      component = names.isEmpty() ? knownComponentName(originComponent, snapshot) : names.last();
    }
    on = component.isEmpty()
             ? QCoreApplication::translate("Selection", "%1 plane of Origin").arg(name)
             : QCoreApplication::translate("Selection", "%1 plane of %2's Origin").arg(name, component);
  } else {
    // A construction plane by its name.
    const DocumentSnapshot::Feature* datum = snapshot.feature(planeId);
    if (datum == nullptr || datum->name.isEmpty()) {
      result.lost = true;
      on = QCoreApplication::translate("Selection", "a plane that is gone");
    } else {
      on = datum->name + elsewhere(datum->component.isEmpty() ? sourceComponent : datum->component);
      // A coordinate system's YZ or XZ plane (mitcad#5469): the own frame
      // Create Sketch stores for a pick of its triad's X or Y line.
      const QString frameName =
          datum->type == QLatin1String("coordinate_system")
              ? coordinateSystemPlaneName(definition.value(QStringLiteral("frame")).toObject())
              : QString();
      if (!frameName.isEmpty()) {
        on = QCoreApplication::translate("Selection", "%1 plane of %2").arg(frameName, on);
      }
    }
  }
  // Redefine Sketch Plane's placement (mitcad#787), the values that are
  // not zero; a developed sketch takes none (mitcad#1768).
  QStringList placed;
  if (!developed && !result.lost) {
    const QJsonObject placement = definition.value(QStringLiteral("placement")).toObject();
    const auto text = [&](const QJsonValue& value) {
      if (valueText) {
        return valueText(value);
      }
      return value.isDouble() ? QString::number(value.toDouble()) : value.toString();
    };
    const struct {
      const char* key;
      const char* label;
    } values[] = {{"offset", QT_TRANSLATE_NOOP("Selection", "offset %1")},
                  {"x", QT_TRANSLATE_NOOP("Selection", "x %1")},
                  {"y", QT_TRANSLATE_NOOP("Selection", "y %1")},
                  {"angle", QT_TRANSLATE_NOOP("Selection", "angle %1")}};
    for (const auto& value : values) {
      const QJsonValue stored = placement.value(QLatin1String(value.key));
      if (stored.isUndefined() || stored.isNull()) {
        continue;
      }
      const QString shown = text(stored).trimmed();
      if (!shown.isEmpty() && !zeroText(shown)) {
        placed << QCoreApplication::translate("Selection", value.label).arg(shown);
      }
    }
    if (placement.value(QStringLiteral("flip")).toBool()) {
      placed << QCoreApplication::translate("Selection", "flipped");
    }
  }
  result.text = QCoreApplication::translate("Selection", "On: %1").arg(on);
  if (!placed.isEmpty()) {
    result.text += QStringLiteral(", ") + placed.join(QStringLiteral(", "));
  }
  return result;
}

QString selectionQuantityText(double value, int power, const QString& unit, LengthDisplay display) {
  // A length in fractional inches with such a display (mitcad#3252).
  const QString fractional = power == 1 ? fractionalLengthText(value, display) : QString();
  return fractional.isEmpty() ? measuredInUnit(value, power, unit) : fractional;
}

QString selectionMeasurementText(const QJsonObject& measured, const QString& unit, LengthDisplay display,
                                 MeasurementLines shown) {
  QStringList lines;
  // `power`: 1 a length, 2 an area, 3 a volume, in the design's unit
  // (mitcad#2787).
  const auto add = [&](const QString& label, const QJsonValue& value, int power) {
    if (!value.isDouble() || !std::isfinite(value.toDouble())) {
      return;
    }
    lines << QStringLiteral("%1: <b>%2</b>")
                 .arg(label.toHtmlEscaped(), selectionQuantityText(value.toDouble(), power, unit, display));
  };
  add(QCoreApplication::translate("Selection", "Length"), measured.value(QStringLiteral("length")), 1);
  if (shown.area) {
    add(QCoreApplication::translate("Selection", "Area"), measured.value(QStringLiteral("area")), 2);
  }
  // A profile's (mitcad#1741).
  add(QCoreApplication::translate("Selection", "Perimeter"), measured.value(QStringLiteral("perimeter")), 1);
  if (shown.volume) {
    add(QCoreApplication::translate("Selection", "Volume"), measured.value(QStringLiteral("volume")), 3);
  }
  const QJsonObject circle = measured.value(QStringLiteral("circle")).toObject();
  const QJsonValue radius = circle.value(QStringLiteral("radius"));
  if (radius.isDouble()) {
    add(QCoreApplication::translate("Selection", "Radius"), radius, 1);
    add(QCoreApplication::translate("Selection", "Diameter"), radius.toDouble() * 2.0, 1);
  }
  // A toroidal face's supporting ring (mitcad#3101), as Measure shows it:
  // its inner diameter where it has an opening, its outer one and its
  // tube's radius.
  const QJsonObject torus = measured.value(QStringLiteral("torus")).toObject();
  add(QCoreApplication::translate("Selection", "Inner diameter"), torus.value(QStringLiteral("inner_diameter")), 1);
  add(QCoreApplication::translate("Selection", "Outer diameter"), torus.value(QStringLiteral("outer_diameter")), 1);
  add(QCoreApplication::translate("Selection", "Tube radius"), torus.value(QStringLiteral("tube_radius")), 1);
  return lines.join(QStringLiteral("<br>"));
}

QJsonValue SelectionItem::reference() const {
  switch (kind) {
  case SelectKind::Face:
    return QJsonObject{{QStringLiteral("body"), owner}, {QStringLiteral("face"), name}};
  case SelectKind::Edge:
    return QJsonObject{{QStringLiteral("body"), owner}, {QStringLiteral("edge"), name}};
  case SelectKind::Vertex:
    return QJsonObject{{QStringLiteral("body"), owner}, {QStringLiteral("vertex"), name}};
  case SelectKind::Body:
    return QJsonObject{{QStringLiteral("body"), owner}};
  case SelectKind::Profile:
    return QJsonObject{{QStringLiteral("sketch"), owner}, {QStringLiteral("region"), name}};
  case SelectKind::SketchCurve:
    return QJsonObject{{QStringLiteral("sketch"), owner}, {QStringLiteral("curve"), name}};
  case SelectKind::SketchPoint:
    return QJsonObject{{QStringLiteral("sketch"), owner}, {QStringLiteral("point"), name}};
  case SelectKind::SketchConstraint:
    return QJsonObject{{QStringLiteral("sketch"), owner}, {QStringLiteral("constraint"), name}};
  case SelectKind::SketchDimension:
    return QJsonObject{{QStringLiteral("sketch"), owner}, {QStringLiteral("dimension"), name}};
  case SelectKind::Sketch:
    return QJsonObject{{QStringLiteral("sketch"), owner}};
  case SelectKind::Plane:
    if (isFixedPlane(*this)) {
      return QJsonDocument::fromJson(name.toUtf8()).object();
    }
    if (isMountFrame(*this)) {
      return QJsonObject{{QStringLiteral("mount"), name}};
    }
    return owner;
  case SelectKind::Feature:
    // A saved input kept as saved (mitcad#4669): the saved value.
    if (isKeptInput(*this)) {
      return keptInputValue(*this);
    }
    // A curve feature's curve (mitcad#5478): the model's `{"feature"}`, as
    // a path and a line name it.
    if (geometry == featureCurveGeometry()) {
      return QJsonObject{{QStringLiteral("feature"), owner}};
    }
    return owner;
  case SelectKind::Point:
    if (isFixedPoint(*this)) {
      return QJsonDocument::fromJson(name.toUtf8()).object();
    }
    return owner;
  case SelectKind::Axis:
    if (isFixedAxis(*this)) {
      return QJsonDocument::fromJson(name.toUtf8()).object();
    }
    return owner;
  case SelectKind::Component:
    return owner;
  case SelectKind::None:
    break;
  }
  return QJsonValue();
}

SelectionItem fixedPlaneItem(const QJsonObject& plane, const QString& occurrence) {
  return {SelectKind::Plane, QStringLiteral("fixed"),
          QString::fromUtf8(QJsonDocument(plane).toJson(QJsonDocument::Compact)), QStringLiteral("plane"),
          occurrence};
}

bool isFixedPlane(const SelectionItem& item) {
  return item.kind == SelectKind::Plane && item.owner == QStringLiteral("fixed") && !item.name.isEmpty();
}

bool isFixedPlaneRef(const QJsonValue& ref) {
  const QJsonObject o = ref.toObject();
  return o.value(QStringLiteral("origin")).toArray().size() == 3 &&
         o.value(QStringLiteral("normal")).toArray().size() == 3;
}

SelectionItem fixedAxisItem(const QJsonObject& axis, const QString& occurrence) {
  return {SelectKind::Axis, QStringLiteral("fixed"),
          QString::fromUtf8(QJsonDocument(axis).toJson(QJsonDocument::Compact)), QStringLiteral("axis"), occurrence};
}

bool isFixedAxis(const SelectionItem& item) {
  return item.kind == SelectKind::Axis && item.owner == QStringLiteral("fixed") && !item.name.isEmpty();
}

bool isFixedAxisRef(const QJsonValue& ref) {
  const QJsonObject o = ref.toObject();
  return o.value(QStringLiteral("origin")).toArray().size() == 3 &&
         o.value(QStringLiteral("direction")).toArray().size() == 3;
}

SelectionItem fixedDirectionItem(const QJsonValue& ref, const QString& occurrence) {
  if (isFixedPlaneRef(ref)) {
    return fixedPlaneItem(ref.toObject(), occurrence);
  }
  if (isFixedAxisRef(ref)) {
    return fixedAxisItem(ref.toObject(), occurrence);
  }
  return SelectionItem();
}

SelectionItem fixedPointItem(const std::array<double, 3>& at, const QString& occurrence) {
  const QJsonObject point{{QStringLiteral("point"), QJsonArray{at[0], at[1], at[2]}}};
  return {SelectKind::Point, QStringLiteral("fixed"),
          QString::fromUtf8(QJsonDocument(point).toJson(QJsonDocument::Compact)), QStringLiteral("point"), occurrence};
}

bool isFixedPoint(const SelectionItem& item) {
  return item.kind == SelectKind::Point && item.owner == QStringLiteral("fixed") && !item.name.isEmpty();
}

std::optional<std::array<double, 3>> fixedPointOf(const SelectionItem& item) {
  if (!isFixedPoint(item)) {
    return std::nullopt;
  }
  const QJsonArray at =
      QJsonDocument::fromJson(item.name.toUtf8()).object().value(QStringLiteral("point")).toArray();
  if (at.size() != 3) {
    return std::nullopt;
  }
  return std::array<double, 3>{at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
}

SelectionItem mountFrameItem(const QString& mount, const QString& occurrence) {
  return {SelectKind::Plane, QStringLiteral("mount"), mount, QStringLiteral("plane"), occurrence};
}

bool isMountFrame(const SelectionItem& item) {
  return item.kind == SelectKind::Plane && item.owner == QStringLiteral("mount") && !item.name.isEmpty();
}

SelectionItem openingEdgeItem(const QString& body, const QJsonObject& opening, const QString& occurrence) {
  return {SelectKind::Edge, body, QString::fromUtf8(QJsonDocument(opening).toJson(QJsonDocument::Compact)),
          QStringLiteral("other"), occurrence};
}

QJsonObject openingOf(const SelectionItem& item) {
  if (!isOpeningEdge(item)) {
    return QJsonObject();
  }
  const QJsonObject named = QJsonDocument::fromJson(item.name.toUtf8()).object();
  // A single free edge's opening (mitcad#1955).
  return isFreeEdge(item) ? named.value(QStringLiteral("opening")).toObject() : named;
}

namespace {

// "F7:mount(end_a)": where the name starts, or -1.
int mountNameStart(const QString& text) {
  const int open = text.indexOf(QStringLiteral(":mount("));
  return open > 0 && text.endsWith(QLatin1Char(')')) ? open + 7 : -1;
}

} // namespace

QString mountFrameName(const SelectionItem& item) {
  const int start = isMountFrame(item) ? mountNameStart(item.name) : -1;
  return start < 0 ? QString() : item.name.mid(start, item.name.size() - start - 1);
}

QString mountFramePart(const SelectionItem& item) {
  const int start = isMountFrame(item) ? mountNameStart(item.name) : -1;
  return start < 0 ? QString() : item.name.left(start - 7);
}

QString SelectionItem::kindName(SelectKind kind, int count) {
  const bool one = count == 1;
  switch (kind) {
  case SelectKind::Face:
    return one ? QStringLiteral("face") : QStringLiteral("faces");
  case SelectKind::Edge:
    return one ? QStringLiteral("edge") : QStringLiteral("edges");
  case SelectKind::Vertex:
    return one ? QStringLiteral("vertex") : QStringLiteral("vertices");
  case SelectKind::Body:
    return one ? QStringLiteral("body") : QStringLiteral("bodies");
  case SelectKind::Profile:
    return one ? QStringLiteral("profile") : QStringLiteral("profiles");
  case SelectKind::SketchCurve:
    return one ? QStringLiteral("sketch curve") : QStringLiteral("sketch curves");
  case SelectKind::SketchPoint:
    return one ? QStringLiteral("sketch point") : QStringLiteral("sketch points");
  case SelectKind::Plane:
    return one ? QStringLiteral("plane") : QStringLiteral("planes");
  case SelectKind::Axis:
    return one ? QStringLiteral("axis") : QStringLiteral("axes");
  case SelectKind::Point:
    return one ? QStringLiteral("point") : QStringLiteral("points");
  case SelectKind::Component:
    return one ? QStringLiteral("component") : QStringLiteral("components");
  case SelectKind::SketchConstraint:
    return one ? QStringLiteral("constraint") : QStringLiteral("constraints");
  case SelectKind::SketchDimension:
    return one ? QStringLiteral("dimension") : QStringLiteral("dimensions");
  case SelectKind::Sketch:
    return one ? QStringLiteral("sketch") : QStringLiteral("sketches");
  case SelectKind::Feature:
    return one ? QStringLiteral("feature") : QStringLiteral("features");
  case SelectKind::None:
    break;
  }
  return QStringLiteral("nothing");
}

namespace {

// A kind's words in the interface language: alone and after a count, each
// in the singular and the plural (the context SelectionKind).
struct KindWords {
  const char* one;
  const char* many;
  const char* countOne;
  const char* countMany;
};

KindWords kindWords(SelectKind kind) {
  switch (kind) {
  case SelectKind::Face:
    return {QT_TRANSLATE_NOOP("SelectionKind", "face"), QT_TRANSLATE_NOOP("SelectionKind", "faces"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 face"), QT_TRANSLATE_NOOP("SelectionKind", "%1 faces")};
  case SelectKind::Edge:
    return {QT_TRANSLATE_NOOP("SelectionKind", "edge"), QT_TRANSLATE_NOOP("SelectionKind", "edges"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 edge"), QT_TRANSLATE_NOOP("SelectionKind", "%1 edges")};
  case SelectKind::Vertex:
    return {QT_TRANSLATE_NOOP("SelectionKind", "vertex"), QT_TRANSLATE_NOOP("SelectionKind", "vertices"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 vertex"), QT_TRANSLATE_NOOP("SelectionKind", "%1 vertices")};
  case SelectKind::Body:
    return {QT_TRANSLATE_NOOP("SelectionKind", "body"), QT_TRANSLATE_NOOP("SelectionKind", "bodies"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 body"), QT_TRANSLATE_NOOP("SelectionKind", "%1 bodies")};
  case SelectKind::Profile:
    return {QT_TRANSLATE_NOOP("SelectionKind", "profile"), QT_TRANSLATE_NOOP("SelectionKind", "profiles"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 profile"), QT_TRANSLATE_NOOP("SelectionKind", "%1 profiles")};
  case SelectKind::SketchCurve:
    return {QT_TRANSLATE_NOOP("SelectionKind", "sketch curve"), QT_TRANSLATE_NOOP("SelectionKind", "sketch curves"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 sketch curve"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 sketch curves")};
  case SelectKind::SketchPoint:
    return {QT_TRANSLATE_NOOP("SelectionKind", "sketch point"), QT_TRANSLATE_NOOP("SelectionKind", "sketch points"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 sketch point"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 sketch points")};
  case SelectKind::Plane:
    return {QT_TRANSLATE_NOOP("SelectionKind", "plane"), QT_TRANSLATE_NOOP("SelectionKind", "planes"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 plane"), QT_TRANSLATE_NOOP("SelectionKind", "%1 planes")};
  case SelectKind::Axis:
    return {QT_TRANSLATE_NOOP("SelectionKind", "axis"), QT_TRANSLATE_NOOP("SelectionKind", "axes"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 axis"), QT_TRANSLATE_NOOP("SelectionKind", "%1 axes")};
  case SelectKind::Point:
    return {QT_TRANSLATE_NOOP("SelectionKind", "point"), QT_TRANSLATE_NOOP("SelectionKind", "points"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 point"), QT_TRANSLATE_NOOP("SelectionKind", "%1 points")};
  case SelectKind::Component:
    return {QT_TRANSLATE_NOOP("SelectionKind", "component"), QT_TRANSLATE_NOOP("SelectionKind", "components"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 component"), QT_TRANSLATE_NOOP("SelectionKind", "%1 components")};
  case SelectKind::SketchConstraint:
    return {QT_TRANSLATE_NOOP("SelectionKind", "constraint"), QT_TRANSLATE_NOOP("SelectionKind", "constraints"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 constraint"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 constraints")};
  case SelectKind::SketchDimension:
    return {QT_TRANSLATE_NOOP("SelectionKind", "dimension"), QT_TRANSLATE_NOOP("SelectionKind", "dimensions"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 dimension"), QT_TRANSLATE_NOOP("SelectionKind", "%1 dimensions")};
  case SelectKind::Sketch:
    return {QT_TRANSLATE_NOOP("SelectionKind", "sketch"), QT_TRANSLATE_NOOP("SelectionKind", "sketches"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 sketch"), QT_TRANSLATE_NOOP("SelectionKind", "%1 sketches")};
  case SelectKind::Feature:
    return {QT_TRANSLATE_NOOP("SelectionKind", "feature"), QT_TRANSLATE_NOOP("SelectionKind", "features"),
            QT_TRANSLATE_NOOP("SelectionKind", "%1 feature"), QT_TRANSLATE_NOOP("SelectionKind", "%1 features")};
  case SelectKind::None:
    break;
  }
  return {nullptr, nullptr, nullptr, nullptr};
}

QString kindTranslated(const char* text) { return QCoreApplication::translate("SelectionKind", text); }

} // namespace

QString SelectionItem::kindText(SelectKind kind, int count) {
  const KindWords words = kindWords(kind);
  if (words.one == nullptr) {
    return QCoreApplication::translate("SelectionKind", "nothing");
  }
  return kindTranslated(count == 1 ? words.one : words.many);
}

QString SelectionItem::countText(SelectKind kind, int count) {
  const KindWords words = kindWords(kind);
  if (words.one == nullptr) {
    return QCoreApplication::translate("SelectionKind", "nothing");
  }
  return kindTranslated(count == 1 ? words.countOne : words.countMany).arg(count);
}

QString SelectionItem::logDescription() const {
  const QString kindText = kindName(kind);
  // Where an occurrence places it (components).
  const QString in = occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + occurrence;
  if (isMountFrame(*this)) {
    return QStringLiteral("mount frame %1").arg(name) + in; // "F7:mount(end_a)"
  }
  switch (kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
    return QStringLiteral("%1 %2 of %3").arg(kindText, name, owner) + in;
  case SelectKind::Profile:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::SketchConstraint:
  case SelectKind::SketchDimension:
    return QStringLiteral("%1 %2 of %3").arg(kindText, name, owner) + in;
  default:
    return QStringLiteral("%1 %2").arg(kindText, owner) + in;
  }
}

QString SelectionItem::creatingFeature() const {
  switch (kind) {
  case SelectKind::Face: {
    // "F3:side(c1)" was made by F3.
    const int colon = name.indexOf(QLatin1Char(':'));
    return colon > 0 ? name.left(colon) : QString();
  }
  case SelectKind::Body: {
    const int dot = owner.indexOf(QLatin1Char('.'));
    return dot > 0 ? owner.left(dot) : QString();
  }
  case SelectKind::Plane:
  case SelectKind::Axis:
  case SelectKind::Point:
  case SelectKind::Sketch:
  case SelectKind::Feature:
    return owner.startsWith(QLatin1Char('F')) ? owner : QString();
  default:
    return QString();
  }
}

QString SelectionItem::wallFeature() const {
  if (kind != SelectKind::Face) {
    return QString();
  }
  // As the model's picks read a wall (core/model/src/sheet/pick.rs,
  // parse_face: SheetCurveId::Generated): a generated curve has a number, a
  // sketch's its segment ("c2[c1,c3]"). Numbers of pieces may follow.
  static const QRegularExpression wall(
      QStringLiteral("^F[0-9]+:sheet_(?:bend_)?side[0-9]+\\((F[0-9]+):sheet_curve\\([0-9]+\\)\\)(?:#[0-9]+)*$"));
  return wall.match(name).captured(1);
}

const std::array<SelectKind, 15>& preferredKindOrder() {
  static const std::array<SelectKind, 15> order = {
      SelectKind::Profile,     SelectKind::Body,  SelectKind::Edge, SelectKind::Face,
      SelectKind::Vertex,      SelectKind::SketchCurve, SelectKind::SketchPoint,
      SelectKind::Plane,       SelectKind::Axis,  SelectKind::Point, SelectKind::Component,
      SelectKind::SketchConstraint, SelectKind::SketchDimension, SelectKind::Sketch,
      SelectKind::Feature};
  return order;
}

SelectKind preferredKind(const Selection& items) {
  for (const SelectKind kind : preferredKindOrder()) {
    for (const SelectionItem& item : items) {
      if (item.kind == kind) {
        return kind;
      }
    }
  }
  return SelectKind::None;
}

Selection itemsOfFirstKind(const std::vector<SelectKind>& kinds,
                           const std::function<std::optional<SelectionItem>(std::size_t)>& resolve) {
  Selection items;
  QSet<SelectionItem> taken;
  for (const SelectKind kind : preferredKindOrder()) {
    for (std::size_t i = 0; i < kinds.size(); ++i) {
      if (kinds[i] != kind) {
        continue;
      }
      const std::optional<SelectionItem> item = resolve(i);
      if (item && item->kind == kind && !taken.contains(*item)) {
        taken.insert(*item);
        items.append(*item);
      }
    }
    if (!items.isEmpty()) {
      break;
    }
  }
  return items;
}

bool isWholeTextProfile(const SelectionItem& item) {
  static const QRegularExpression wholeText(QStringLiteral("^r\\{t\\d+\\}$"));
  return item.kind == SelectKind::Profile && wholeText.match(item.name).hasMatch();
}

bool isTextOutline(const SelectionItem& item) {
  static const QRegularExpression textId(QStringLiteral("^t\\d+$"));
  return item.kind == SelectKind::SketchCurve && textId.match(item.name).hasMatch();
}

bool isTextRegion(const SelectionItem& item) {
  static const QRegularExpression letter(QStringLiteral("^r\\{t\\d+\\.g"));
  return item.kind == SelectKind::Profile && letter.match(item.name).hasMatch();
}

bool sameEntry(const SelectionItem& a, const SelectionItem& b, const ItemResolver& resolve) {
  if (a == b) {
    return true;
  }
  if (a.kind != SelectKind::Profile || b.kind != SelectKind::Profile || a.owner != b.owner) {
    return false;
  }
  if (a.name == b.name) {
    return true; // placed by another occurrence, or by none
  }
  // A whole text (mitcad#4339) is no letter, even of a one-letter text.
  if (!resolve || isWholeTextProfile(a) || isWholeTextProfile(b)) {
    return false;
  }
  QStringList regions = resolve(a);
  QStringList others = resolve(b);
  regions.sort();
  others.sort();
  return !regions.isEmpty() && regions == others;
}

namespace {

// The regions of `item` that `entry` also means, when `entry` means every
// region `item` does: `item` is `entry`'s region or pieces of it (a split
// region, mitcad#410). Empty otherwise.
QStringList piecesOf(const SelectionItem& entry, const SelectionItem& item, const ItemResolver& resolve) {
  // A whole text clicked (mitcad#4339) is an entry of its own, never a
  // piece of the letters held.
  if (!resolve || entry.kind != SelectKind::Profile || item.kind != SelectKind::Profile ||
      entry.owner != item.owner || isWholeTextProfile(item)) {
    return {};
  }
  const QStringList pieces = resolve(item);
  if (pieces.isEmpty()) {
    return {};
  }
  const QStringList regions = resolve(entry);
  const bool inside = std::all_of(pieces.cbegin(), pieces.cend(),
                                  [&](const QString& piece) { return regions.contains(piece); });
  return inside ? pieces : QStringList();
}

} // namespace

bool containsEntry(const Selection& items, const SelectionItem& item, const ItemResolver& resolve) {
  return std::any_of(items.cbegin(), items.cend(), [&](const SelectionItem& entry) {
    return sameEntry(entry, item, resolve) || !piecesOf(entry, item, resolve).isEmpty();
  });
}

int removeEntry(Selection& items, const SelectionItem& item, const ItemResolver& resolve) {
  Selection kept;
  int changed = 0;
  for (const SelectionItem& entry : items) {
    if (sameEntry(entry, item, resolve)) {
      ++changed;
      continue;
    }
    const QStringList taken = piecesOf(entry, item, resolve);
    if (taken.isEmpty()) {
      kept.append(entry);
      continue;
    }
    // A piece of a split region clicked off: the other pieces stay
    // selected, each under its own key (the entry's key would mean all of
    // them again), the main one first.
    ++changed;
    for (const QString& region : resolve(entry)) {
      if (!taken.contains(region)) {
        SelectionItem piece = entry;
        piece.name = region;
        piece.at.reset();
        kept.append(piece);
      }
    }
  }
  // A piece kept may already be an entry of its own.
  items = changed > 0 ? uniqueProfiles(kept, resolve) : kept;
  return changed;
}

bool toggleEntry(Selection& items, const SelectionItem& item, const ItemResolver& resolve) {
  if (removeEntry(items, item, resolve) > 0) {
    return false;
  }
  items.append(item);
  return true;
}

Selection uniqueProfiles(const Selection& items, const ItemResolver& resolve) {
  // containsEntry for each item against the entries kept before it, by their
  // names and regions looked up (mitcad#6402): each compared with every one
  // before, a dense sketch's 271 profiles took 36 000 comparisons, a third of
  // a second at an edit's start.
  Selection unique;
  QSet<QString> names;                      // "<sketch>|<region>" of the entries
  QHash<QString, QVector<qsizetype>> holds; // by region: the entries that mean it too
  QVector<QStringList> meant;               // each entry's regions
  const auto keyOf = [](const SelectionItem& item, const QString& region) {
    return item.owner + QLatin1Char('|') + region;
  };
  for (const SelectionItem& item : items) {
    if (item.kind != SelectKind::Profile) {
      unique.append(item);
      continue;
    }
    const QString name = keyOf(item, item.name);
    if (names.contains(name)) {
      continue;
    }
    const QStringList regions = resolve ? resolve(item) : QStringList();
    // A whole text (mitcad#4339) is never a piece of the letters kept.
    if (!regions.isEmpty() && !isWholeTextProfile(item)) {
      const QVector<qsizetype> with = holds.value(keyOf(item, regions.first()));
      const bool held = std::any_of(with.cbegin(), with.cend(), [&regions, &meant](qsizetype entry) {
        return std::all_of(regions.cbegin(), regions.cend(),
                           [&](const QString& region) { return meant.at(entry).contains(region); });
      });
      if (held) {
        continue;
      }
    }
    names.insert(name);
    for (const QString& region : regions) {
      holds[keyOf(item, region)].append(meant.size());
    }
    meant.append(regions);
    unique.append(item);
  }
  return unique;
}

QString summarize(const Selection& items) {
  if (items.isEmpty()) {
    return QStringLiteral("nothing");
  }
  QMap<unsigned, int> counts;
  for (const SelectionItem& item : items) {
    ++counts[static_cast<unsigned>(item.kind)];
  }
  QStringList parts;
  for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
    parts << QStringLiteral("%1 %2").arg(it.value()).arg(
                 SelectionItem::kindName(static_cast<SelectKind>(it.key()), it.value()));
  }
  return parts.join(QStringLiteral(", "));
}

QString summarizeText(const Selection& items) {
  if (items.isEmpty()) {
    return QCoreApplication::translate("SelectionKind", "nothing");
  }
  QMap<unsigned, int> counts;
  for (const SelectionItem& item : items) {
    ++counts[static_cast<unsigned>(item.kind)];
  }
  QStringList parts;
  for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
    parts << SelectionItem::countText(static_cast<SelectKind>(it.key()), it.value());
  }
  return parts.join(QStringLiteral(", "));
}

QString featureCurveGeometry() { return QStringLiteral("curve"); }

SelectionItem featureCurveItem(const QString& feature, const QString& occurrence) {
  SelectionItem item{SelectKind::Feature, feature, QString(), featureCurveGeometry()};
  item.occurrence = occurrence;
  return item;
}

bool isFeatureCurve(const SelectionItem& item) {
  return item.kind == SelectKind::Feature && item.geometry == featureCurveGeometry();
}

namespace {

// The entry of `list` (the sketch answer's entities, constraints,
// dimensions) whose `field` is `id`.
QJsonObject entryWith(const QJsonObject& sketch, const char* list, const char* field, const QString& id) {
  for (const QJsonValue& value : sketch.value(QLatin1String(list)).toArray()) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QLatin1String(field)).toString() == id) {
      return entry;
    }
  }
  return {};
}

double pointDistance(const QJsonArray& a, const QJsonArray& b) {
  if (a.size() < 2 || b.size() < 2) {
    return std::nan("");
  }
  return std::hypot(a.at(0).toDouble() - b.at(0).toDouble(), a.at(1).toDouble() - b.at(1).toDouble());
}

QString selectionText(const char* text) { return QCoreApplication::translate("Selection", text); }

// A sketch curve's type in words (the sketch definition's entity types).
QString curveWord(const QString& type) {
  if (type == QStringLiteral("line")) return selectionText("Line");
  if (type == QStringLiteral("circle")) return selectionText("Circle");
  if (type == QStringLiteral("arc")) return selectionText("Arc");
  if (type == QStringLiteral("ellipse")) return selectionText("Ellipse");
  if (type == QStringLiteral("elliptical_arc")) return selectionText("Elliptical arc");
  if (type == QStringLiteral("spline") || type == QStringLiteral("fitted_spline")) return selectionText("Spline");
  if (type == QStringLiteral("conic")) return selectionText("Conic");
  return selectionText("Curve");
}

} // namespace

SketchItemCard sketchItemCard(const SelectionItem& item, const QJsonObject& sketch, const QString& sketchName,
                              const std::function<QString(const QString&)>& constraintName,
                              const QString& unit, MeasurementLines shown) {
  SketchItemCard card;
  // "<kind> of Sketch3"; without the sketch's name the kind alone.
  const auto where = [&sketchName](const QString& kind) {
    return sketchName.isEmpty() ? kind : selectionText("%1 of %2").arg(kind, sketchName);
  };
  QJsonObject measured;
  switch (item.kind) {
  case SelectKind::Profile: {
    card.title = where(selectionText("Profile"));
    const QJsonObject region = entryWith(sketch, "regions", "key", item.name);
    measured.insert(QStringLiteral("area"), region.value(QStringLiteral("area")));
    measured.insert(QStringLiteral("perimeter"), region.value(QStringLiteral("perimeter")));
    break;
  }
  case SelectKind::SketchCurve: {
    const QJsonObject curve = entryWith(sketch, "entities", "id", item.name);
    const QString type = curve.value(QStringLiteral("type")).toString();
    card.title = where(curve.isEmpty() ? SelectionItem::kindText(item.kind) : curveWord(type));
    if (card.title.at(0).isLower()) {
      card.title[0] = card.title.at(0).toUpper();
    }
    const QJsonObject geometry = curve.value(QStringLiteral("geometry")).toObject();
    if (type == QStringLiteral("line")) {
      measured.insert(QStringLiteral("length"), pointDistance(geometry.value(QStringLiteral("start")).toArray(),
                                                              geometry.value(QStringLiteral("end")).toArray()));
    } else if (type == QStringLiteral("circle") || type == QStringLiteral("arc")) {
      const double radius = geometry.value(QStringLiteral("radius")).toDouble(std::nan(""));
      if (type == QStringLiteral("arc")) {
        double sweep = geometry.value(QStringLiteral("end_angle")).toDouble() -
                       geometry.value(QStringLiteral("start_angle")).toDouble();
        const double turn = 2.0 * std::acos(-1.0);
        sweep = std::fmod(std::fmod(sweep, turn) + turn, turn); // counter-clockwise
        measured.insert(QStringLiteral("length"), radius * sweep);
      }
      measured.insert(QStringLiteral("circle"), QJsonObject{{QStringLiteral("radius"), radius}});
    }
    break;
  }
  case SelectKind::SketchPoint:
    card.title = where(selectionText("Point"));
    break;
  case SelectKind::SketchConstraint: {
    // A fixed entity's lock is "fix:<entity>".
    const bool fix = item.name.startsWith(QStringLiteral("fix:"));
    // A joint's Coincident symbol is "joint:<point>" (mitcad#5551).
    const bool joint = item.name.startsWith(QStringLiteral("joint:"));
    const QString type = fix     ? QStringLiteral("fix")
                         : joint ? QStringLiteral("coincident")
                                 : entryWith(sketch, "constraints", "id", item.name).value(QStringLiteral("type")).toString();
    const QString kind = fix ? selectionText("Fix")
                         : type.isEmpty() || !constraintName ? QString()
                                                             : constraintName(type);
    if (kind.isEmpty()) {
      card.title = sketchName.isEmpty() ? selectionText("Constraint")
                                        : selectionText("Constraint in %1").arg(sketchName);
    } else {
      card.title = sketchName.isEmpty() ? selectionText("%1 constraint").arg(kind)
                                        : selectionText("%1 constraint in %2").arg(kind, sketchName);
    }
    break;
  }
  case SelectKind::SketchDimension: {
    QJsonObject dimension = entryWith(sketch, "dimensions", "id", item.name);
    if (dimension.isEmpty()) {
      // The distance label of an offset of an ellipse or a spline is no
      // dimension (mitcad#7206); it is named by the offset.
      dimension = entryWith(sketch, "derived_offset_labels", "offset", item.name);
    }
    // Its parameter's name is the user's (they rename it, formulas use it).
    QString parameter = dimension.value(QStringLiteral("value")).toString();
    if (parameter.isEmpty()) {
      parameter = dimension.value(QStringLiteral("reference")).toString();
    }
    const QString kind = parameter.isEmpty() ? selectionText("Dimension")
                                             : selectionText("Dimension %1").arg(parameter);
    card.title = sketchName.isEmpty() ? kind : selectionText("%1 in %2").arg(kind, sketchName);
    const QJsonValue value = dimension.value(QStringLiteral("measured"));
    if (value.isDouble() && std::isfinite(value.toDouble())) {
      const QString type = dimension.value(QStringLiteral("type")).toString();
      const bool angle = type == QStringLiteral("angle") || type == QStringLiteral("arc_angle") ||
                         type == QStringLiteral("handle_angle") || type == QStringLiteral("segment_angle");
      // A length in the design's unit (mitcad#2787).
      card.measurements = selectionText("Value: <b>%1 %2</b>")
                              .arg(angle ? QString::number(value.toDouble() * 180.0 / std::acos(-1.0), 'g', 6)
                                         : measuredNumber(value.toDouble(), 1, unit),
                                   angle ? QStringLiteral("°") : measuredUnit(1, unit));
    }
    break;
  }
  default:
    card.title = SelectionItem::kindText(item.kind);
    break;
  }
  if (card.measurements.isEmpty()) {
    card.measurements = selectionMeasurementText(measured, unit, LengthDisplay::Decimal, shown);
  }
  card.measured = measured; // the card's totals (mitcad#4624)
  return card;
}

// --- Saved inputs kept as saved (mitcad#4669)

SelectionItem keptInputItem(const QJsonValue& saved, const QString& what) {
  QJsonDocument document;
  if (saved.isObject()) {
    document = QJsonDocument(saved.toObject());
  } else {
    // A value that is no object (a point's reference by name): wrapped.
    document = QJsonDocument(QJsonArray{saved});
  }
  return {SelectKind::Feature, QStringLiteral("kept"), QString::fromUtf8(document.toJson(QJsonDocument::Compact)),
          what};
}

bool isKeptInput(const SelectionItem& item) {
  return item.kind == SelectKind::Feature && item.owner == QStringLiteral("kept") && !item.name.isEmpty();
}

QJsonValue keptInputValue(const SelectionItem& item) {
  if (!isKeptInput(item)) {
    return QJsonValue(QJsonValue::Undefined);
  }
  const QJsonDocument document = QJsonDocument::fromJson(item.name.toUtf8());
  if (document.isArray()) {
    return document.array().isEmpty() ? QJsonValue(QJsonValue::Undefined) : document.array().first();
  }
  return document.object();
}

QString keptInputText(const SelectionItem& item) {
  const QString& what = item.geometry;
  if (what == QStringLiteral("fixed_path")) {
    return QCoreApplication::translate("Selection", "Fixed path, kept as saved");
  }
  if (what == QStringLiteral("curves")) {
    return QCoreApplication::translate("Selection", "Curves or edges, kept as saved");
  }
  if (what == QStringLiteral("fixed_point")) {
    return QCoreApplication::translate("Selection", "Fixed point, kept as saved");
  }
  if (what == QStringLiteral("profile_curves")) {
    return QCoreApplication::translate("Selection", "Profile of curves, kept as saved");
  }
  if (what == QStringLiteral("match")) {
    return QCoreApplication::translate("Selection", "Matching points, kept as saved");
  }
  return QCoreApplication::translate("Selection", "Section, kept as saved");
}

} // namespace mitcad
