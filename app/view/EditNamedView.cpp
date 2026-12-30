// SPDX-License-Identifier: MIT
#include "EditNamedView.hpp"

#include <cmath>
#include <memory>
#include <optional>

#include <QChar>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QStringList>
#include <QtLogging>

#include <gp_XYZ.hxx>

#include "../OcctViewer.hpp"
#include "../framework/LengthUnits.hpp"
#include "ViewAngles.hpp"
#include "ViewController.hpp"

namespace mitcad {

namespace {

constexpr double kDegreesPerRadian = 180.0 / 3.14159265358979323846;

QString viewKey() { return QStringLiteral("view"); }
QString pitchKey() { return QStringLiteral("pitch"); }
QString yawKey() { return QStringLiteral("yaw"); }
QString rollKey() { return QStringLiteral("roll"); }

gp_XYZ pointOf(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return gp_XYZ(a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble());
}

QJsonArray arrayOf(const gp_XYZ& v) { return QJsonArray{v.X(), v.Y(), v.Z()}; }

// An angle in degrees as the fields show it: the number, at most six
// decimals (what the camera's own rounding leaves of a whole degree reads
// as that degree), and the degree sign.
QString degreesText(double degrees) { return plainDecimal(degrees, 6) + QChar(0x00B0); }

// The fields' angles in degrees as the view takes them: pitch held to
// -90°..90°, yaw and roll wrapped to -180°..180°.
ViewAngles anglesOf(const CommandState& state) {
  ViewAngles angles;
  angles.pitch = clampPitch(state.value(pitchKey()) * kDegreesPerRadian);
  angles.yaw = wrapDegrees(state.value(yawKey()) * kDegreesPerRadian);
  angles.roll = wrapDegrees(state.value(rollKey()) * kDegreesPerRadian);
  return angles;
}

} // namespace

QString editNamedViewCommandId() { return QStringLiteral("view.edit_named_view"); }

CommandDef editNamedViewCommand(OcctViewer& viewer) {
  CommandDef def;
  def.id = QStringLiteral("view.edit_named_view"); // editNamedViewCommandId()
  def.name = QObject::tr("Edit Named View");
  def.icon = QStringLiteral("named-view");
  def.tooltip = QObject::tr("Sets a named view's Pitch, Yaw and Roll as numbers");
  def.keywords = {QStringLiteral("pitch"), QStringLiteral("yaw"), QStringLiteral("roll"),
                  QStringLiteral("view angles"), QStringLiteral("camera"), QStringLiteral("named view")};
  // Opened from a named view's Browser row only (Edit Named View…), which
  // gives it the view; not offered elsewhere.
  def.hiddenInUi = true;
  // OK runs add_named_view with replace: the model's own undo step,
  // "Change Named View <name>".
  def.modelCommand = true;
  // "Editing named view Detail with Edit Named View".
  def.editedKind = QStringLiteral("named view");
  def.loadForHover = false;
  def.inputs = {
      valueInput(pitchKey(), QObject::tr("Pitch", "a view's turn up or down"), ValueKind::Angle, degreesText(0.0))
          .withTooltip(QObject::tr("How far above the horizon the view looks from: 90° from the top, -90° from below")),
      valueInput(yawKey(), QObject::tr("Yaw"), ValueKind::Angle, degreesText(0.0))
          .withTooltip(QObject::tr("The turn about Z: 0° from the front, 90° from the left, -90° from the right")),
      valueInput(rollKey(), QObject::tr("Roll"), ValueKind::Angle, degreesText(0.0))
          .withTooltip(QObject::tr("The turn about the line of sight; a positive roll turns the model clockwise")),
  };
  // The view the 3D view showed before the panel opened, which Cancel puts
  // back.
  auto before = std::make_shared<std::optional<CameraState>>();
  def.load = [&viewer, before](const QJsonObject& view, CommandState& state, const CommandContext&) {
    if (!before->has_value()) {
      *before = viewer.camera();
    }
    state.setObject(viewKey(), view);
    const ViewAngles angles = viewAnglesOf(pointOf(view.value(QStringLiteral("eye"))),
                                           pointOf(view.value(QStringLiteral("target"))),
                                           pointOf(view.value(QStringLiteral("up"))));
    state.setText(pitchKey(), degreesText(angles.pitch));
    state.setText(yawKey(), degreesText(angles.yaw));
    state.setText(rollKey(), degreesText(angles.roll));
    // For UI tests: the angles the panel opens with.
    qDebug().noquote() << QStringLiteral("Edit Named View %1: pitch %2, yaw %3, roll %4")
                              .arg(view.value(QStringLiteral("name")).toString(), plainDecimal(angles.pitch, 6),
                                   plainDecimal(angles.yaw, 6), plainDecimal(angles.roll, 6));
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    const QJsonObject view = state.object(viewKey());
    if (view.isEmpty()) {
      return Built::failure(QObject::tr("Open the named view from its row in the Browser."));
    }
    if (!std::isfinite(state.value(pitchKey()))) {
      return Built::failure(QObject::tr("Pitch: check the value."), pitchKey());
    }
    if (!std::isfinite(state.value(yawKey()))) {
      return Built::failure(QObject::tr("Yaw: check the value."), yawKey());
    }
    if (!std::isfinite(state.value(rollKey()))) {
      return Built::failure(QObject::tr("Roll: check the value."), rollKey());
    }
    // The view turned about its target: its distance, height and
    // projection kept.
    const ViewFrame frame = viewFrameOf(anglesOf(state));
    const gp_XYZ target = pointOf(view.value(QStringLiteral("target")));
    const double distance = (pointOf(view.value(QStringLiteral("eye"))) - target).Modulus();
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_named_view")},
                        {QStringLiteral("name"), view.value(QStringLiteral("name"))},
                        {QStringLiteral("eye"), arrayOf(target + frame.toEye.XYZ() * distance)},
                        {QStringLiteral("target"), view.value(QStringLiteral("target"))},
                        {QStringLiteral("up"), arrayOf(frame.up.XYZ())},
                        {QStringLiteral("height"), view.value(QStringLiteral("height"))},
                        {QStringLiteral("replace"), true}};
    if (view.value(QStringLiteral("perspective")).toBool()) {
      command.insert(QStringLiteral("perspective"), true);
    }
    if (view.value(QStringLiteral("orthographic_faces")).toBool()) {
      command.insert(QStringLiteral("orthographic_faces"), true);
    }
    return Built::of({{QStringLiteral("commands"), QJsonArray{command}}});
  };
  // The 3D view shows the view as the values change; nothing is changed in
  // the design before OK.
  def.acceptPreview = [&viewer](const QJsonObject& built) -> QString {
    const QJsonArray commands = built.value(QStringLiteral("commands")).toArray();
    if (!commands.isEmpty()) {
      viewer.setCamera(ViewController::cameraOf(commands.first().toObject()));
    }
    return QString();
  };
  // Cancel (Esc, or the panel discarded): the view as it was before the
  // panel; OK keeps the changed view shown.
  def.ended = [&viewer, before](bool committed) {
    if (!committed && before->has_value()) {
      viewer.setCamera(**before);
      qDebug().noquote() << QStringLiteral("Edit Named View: the view before it restored");
    }
    before->reset();
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    const ViewAngles angles = anglesOf(state);
    return QStringLiteral("Changed named view %1: pitch %2, yaw %3, roll %4")
        .arg(state.object(viewKey()).value(QStringLiteral("name")).toString(), plainDecimal(angles.pitch, 6),
             plainDecimal(angles.yaw, 6), plainDecimal(angles.roll, 6));
  };
  return def;
}

} // namespace mitcad
