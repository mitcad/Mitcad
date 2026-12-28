// SPDX-License-Identifier: MIT
// Silhouette Curve (mitcad#7003, GitHub mitcad/Mitcad#1955;
// app/command-notes/silhouette-curve.md): a curve feature where the picked
// faces, or a whole body's, turn away from a direction, or where their draft
// along it is an angle. In the Surface tab's Curves group after Intersection
// Curve. The direction is picked as Draft's Pull Direction is.
#include <QJsonArray>
#include <QJsonObject>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kSilhouetteFaces = QStringLiteral("faces");
const QString kSilhouetteBodies = QStringLiteral("bodies");
const QString kSilhouetteDirection = QStringLiteral("direction");
const QString kSilhouetteAngle = QStringLiteral("angle");
const QString kSilhouetteFlip = QStringLiteral("flip");
const QString kNoDraft = QStringLiteral("0 deg");

} // namespace

CommandDef silhouetteCurveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("surface.silhouette_curve");
  def.name = QObject::tr("Silhouette Curve");
  def.icon = QStringLiteral("silhouette-curve");
  def.tooltip = QObject::tr("Curves where faces turn away from a direction or have a draft angle along it");
  def.keywords = {QStringLiteral("parting line"), QStringLiteral("split line"), QStringLiteral("isocline"),
                  QStringLiteral("draft"),        QStringLiteral("outline"),    QStringLiteral("mould"),
                  QStringLiteral("mold"),         QStringLiteral("3d curve"),   QStringLiteral("curve")};
  def.featureType = QStringLiteral("silhouette_curve");
  def.inputs = {
      selectionInput(kSilhouetteFaces, QObject::tr("Faces/Bodies"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withoutMeshes()
          .withTooltip(QObject::tr("The faces the curves are found on; a body stands for all its faces")),
      selectionInput(kSilhouetteDirection, QObject::tr("Direction"), kPlaneKinds | kAxisKinds, 1, 1)
          .withAccepts([](const SelectionItem& item) { return isPlanar(item) || isAxial(item); })
          .withTooltip(QObject::tr("An axis, a straight edge, a sketch line or a plane's normal")),
      valueInput(kSilhouetteAngle, QObject::tr("Draft Angle"), ValueKind::Angle, kNoDraft)
          .withTooltip(QObject::tr("The draft the faces have on the curves; 0 for the silhouette")),
      flipInput(kSilhouetteFlip, QObject::tr("Flip"))
          .withTooltip(QObject::tr("Measure the draft against the direction")),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    QJsonArray faces;
    QJsonArray bodies;
    for (const SelectionItem& item : state.items(kSilhouetteFaces)) {
      if (item.kind == SelectKind::Body) {
        bodies.append(item.owner);
      } else {
        faces.append(item.reference());
      }
    }
    if (faces.isEmpty() && bodies.isEmpty()) {
      return Built::failure(QObject::tr("Select the faces or bodies to find the curves on."), kSilhouetteFaces);
    }
    const Selection& direction = state.items(kSilhouetteDirection);
    if (direction.isEmpty()) {
      return Built::failure(QObject::tr("Select the direction the faces turn away from."), kSilhouetteDirection);
    }
    QJsonObject feature{{QStringLiteral("type"), QStringLiteral("silhouette_curve")},
                        {kSilhouetteDirection, direction.first().reference()}};
    if (!faces.isEmpty()) {
      feature.insert(kSilhouetteFaces, faces);
    }
    if (!bodies.isEmpty()) {
      feature.insert(kSilhouetteBodies, bodies);
    }
    if (state.checked(kSilhouetteFlip)) {
      feature.insert(kSilhouetteFlip, true);
    }
    // 0 is the silhouette: no angle, and no parameter for it.
    if (nonZero(state, kSilhouetteAngle)) {
      feature.insert(kSilhouetteAngle, state.expression(kSilhouetteAngle));
    }
    return Built::of(feature);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    Selection picked;
    for (const QJsonValue& face : feature.value(kSilhouetteFaces).toArray()) {
      const SelectionItem item = itemOf(face, model);
      if (item.isValid()) {
        picked.append(item);
      }
    }
    picked += bodiesOf(feature.value(kSilhouetteBodies).toArray());
    state.setItems(kSilhouetteFaces, picked);
    const SelectionItem direction = itemOf(feature.value(kSilhouetteDirection), model);
    state.setItems(kSilhouetteDirection, direction.isValid() ? Selection{direction} : Selection{});
    state.setText(kSilhouetteAngle, kNoDraft);
    loadValue(state, kSilhouetteAngle, feature.value(kSilhouetteAngle), feature, model);
    state.setChecked(kSilhouetteFlip, feature.value(kSilhouetteFlip).toBool());
  };

  // A direction fixed in space has no pick to show.
  def.canEdit = [&context](const QJsonObject& feature) {
    return isShowable(feature.value(kSilhouetteDirection), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    QString text =
        QStringLiteral("Added silhouette curve on %1 face(s) or bod(ies)").arg(state.items(kSilhouetteFaces).size());
    if (nonZero(state, kSilhouetteAngle)) {
      text += QStringLiteral(", draft angle %1 deg").arg(degrees(state.value(kSilhouetteAngle)));
    }
    if (state.checked(kSilhouetteFlip)) {
      text += QStringLiteral(", flipped");
    }
    return text;
  };
  return def;
}

} // namespace mitcad::cmd
