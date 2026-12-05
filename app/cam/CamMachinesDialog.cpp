// SPDX-License-Identifier: MIT
// Machines and Tools… (mitcad#1013; CamMachinesDialog.hpp).
#include "CamMachinesDialog.hpp"
#include "CamMachinesShared.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <functional>
#include <iterator>
#include <memory>
#include <optional>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QDragEnterEvent>
#include <QDropEvent>
#include <QFile>
#include <QDir>
#include <QFileInfo>
#include <QKeySequence>
#include <QMimeData>
#include <QSaveFile>
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QLocale>
#include <QMenu>
#include <QMessageBox>
#include <QPaintEvent>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QPushButton>
#include <QRectF>
#include <QSettings>
#include <QSignalBlocker>
#include <QSplitter>
#include <QTimer>
#include <QSpinBox>
#include <QStringList>
#include <QTabBar>
#include <QTabWidget>
#include <QTransform>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../framework/WindowStyle.hpp"

namespace mitcad {

namespace cammachines {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

double numberOf(const QJsonObject& object, const char* key, double fallback) {
  return object.value(QLatin1String(key)).toDouble(fallback);
}

// A number without trailing zeros, as typed back into a field.
QString plain(double value) {
  QString shown = QString::number(value, 'f', 4);
  while (shown.contains(QLatin1Char('.')) && (shown.endsWith(QLatin1Char('0')) || shown.endsWith(QLatin1Char('.')))) {
    shown.chop(1);
  }
  return shown == QStringLiteral("-0") ? QStringLiteral("0") : shown;
}

// The tool shapes by the model's kinds, with their names.
const QStringList& shapeKinds() {
  static const QStringList kinds{QStringLiteral("flat"),  QStringLiteral("ball"),    QStringLiteral("bull"),
                                 QStringLiteral("drill"), QStringLiteral("chamfer"), QStringLiteral("engraver")};
  return kinds;
}

// A lathe's tool kinds (mitcad#2230), the model's lathe tools.
const QStringList& latheKinds() {
  static const QStringList kinds{QStringLiteral("turning"), QStringLiteral("boring"), QStringLiteral("grooving"),
                                 QStringLiteral("parting"), QStringLiteral("threading")};
  return kinds;
}

QString shapeName(const QString& kind) {
  if (kind == QStringLiteral("flat")) return CamMachinesDialog::tr("Flat end mill");
  if (kind == QStringLiteral("ball")) return CamMachinesDialog::tr("Ball end mill");
  if (kind == QStringLiteral("bull")) return CamMachinesDialog::tr("Bull nose end mill");
  if (kind == QStringLiteral("drill")) return CamMachinesDialog::tr("Drill");
  if (kind == QStringLiteral("chamfer")) return CamMachinesDialog::tr("Chamfer mill");
  if (kind == QStringLiteral("engraver")) return CamMachinesDialog::tr("Engraving cutter");
  if (kind == QStringLiteral("turning")) return CamMachinesDialog::tr("Turning tool");
  if (kind == QStringLiteral("boring")) return CamMachinesDialog::tr("Boring bar");
  if (kind == QStringLiteral("grooving")) return CamMachinesDialog::tr("Grooving tool");
  if (kind == QStringLiteral("parting")) return CamMachinesDialog::tr("Parting tool");
  if (kind == QStringLiteral("threading")) return CamMachinesDialog::tr("Threading tool");
  if (kind == QStringLiteral("router")) return CamMachinesDialog::tr("Router bit");
  return kind;
}

// A router bit's profiles (mitcad#2604), the model's `RouterProfile`; a
// custom profile (points) is offered only for a bit that has one.
const QStringList& routerProfiles() {
  static const QStringList profiles{QStringLiteral("straight"), QStringLiteral("dovetail"), QStringLiteral("chamfer"),
                                    QStringLiteral("roundover"), QStringLiteral("cove"),     QStringLiteral("ogee"),
                                    QStringLiteral("bead")};
  return profiles;
}

QString routerProfileName(const QString& profile) {
  if (profile == QStringLiteral("straight")) return CamMachinesDialog::tr("Straight");
  if (profile == QStringLiteral("dovetail")) return CamMachinesDialog::tr("Dovetail");
  if (profile == QStringLiteral("chamfer")) return CamMachinesDialog::tr("Chamfer");
  if (profile == QStringLiteral("roundover")) return CamMachinesDialog::tr("Roundover");
  if (profile == QStringLiteral("cove")) return CamMachinesDialog::tr("Cove");
  if (profile == QStringLiteral("ogee")) return CamMachinesDialog::tr("Ogee");
  if (profile == QStringLiteral("bead")) return CamMachinesDialog::tr("Bead");
  return CamMachinesDialog::tr("Custom");
}

// The router profiles sized by a radius, whose diameter follows from it
// and the bearing (the tool's diameter is then sent as 0, the bit's own).
bool routerByRadius(const QString& profile) {
  return profile == QStringLiteral("roundover") || profile == QStringLiteral("cove") ||
         profile == QStringLiteral("ogee") || profile == QStringLiteral("bead");
}

// Whether a machine (`cam_machines`' `machine`) is a lathe.
bool isLathe(const QJsonObject& body) { return body.value(QStringLiteral("lathe")).isObject(); }

// Whether a lathe has a C axis and live tools (mitcad#2067): milling tools
// and drills on its turret are its live tools.
bool latheMills(const QJsonObject& body) {
  const QJsonObject axes =
      body.value(QStringLiteral("lathe")).toObject().value(QStringLiteral("axes")).toObject();
  return axes.value(QStringLiteral("c")).toBool() && axes.value(QStringLiteral("live_tools")).toBool();
}

QJsonArray toolsOf(const QJsonObject& machine) {
  return machine.value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray();
}

QJsonArray toolsOf(const QJsonObject& machine, const QList<int>& numbers) {
  // In the order of `numbers` (the table's).
  QJsonArray out;
  const QJsonArray tools = toolsOf(machine);
  for (const int number : numbers) {
    for (const QJsonValue& value : tools) {
      if (value.toObject().value(QStringLiteral("number")).toInt() == number) {
        out.append(value);
      }
    }
  }
  return out;
}

QJsonObject putForm(QJsonObject machine) {
  machine.remove(QStringLiteral("used_by"));
  machine.remove(QStringLiteral("version"));
  return machine;
}

QJsonArray machinesOf(const CamMachinesDialog::Host& host) {
  try {
    return host.query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
        .toObject()
        .value(QStringLiteral("machines"))
        .toArray();
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM machines not read: %1").arg(QString::fromUtf8(e.what()));
    return {};
  }
}

QString toolLabel(int number, const QString& name) {
  return name.isEmpty() ? QStringLiteral("T%1").arg(number) : QStringLiteral("T%1 %2").arg(number).arg(name);
}

QString listed(const QStringList& lines, int most) {
  return lines.mid(0, most).join(QStringLiteral("\n")) + (lines.size() > most ? QStringLiteral("\n…") : QString());
}

QString libraryLabel(const QString& library) {
  return library == QStringLiteral("project") ? CamMachinesDialog::tr("This project's library")
                                               : CamMachinesDialog::tr("My library");
}

CamMachinesDialog::Host libraryHost(const CamMachinesDialog::Host& design) {
  CamMachinesDialog::Host host = design;
  const QString library = design.library;
  const QString project = design.projectFolder;
  const auto inLibrary = [library, project](QJsonObject object) {
    object.insert(QStringLiteral("library"), library);
    if (!project.isEmpty()) {
      object.insert(QStringLiteral("project"), project);
    }
    return object;
  };
  host.query = [query = design.query, inLibrary, library, project](const QJsonObject& asked) -> QJsonValue {
    const QString name = asked.value(QStringLiteral("query")).toString();
    // A library's machines have no operations.
    if (name == QStringLiteral("cam_tool_uses")) {
      return QJsonObject{{QStringLiteral("machine"), asked.value(QStringLiteral("machine"))},
                         {QStringLiteral("uses"), QJsonArray()},
                         {QStringLiteral("missing"), QJsonArray()}};
    }
    if (name != QStringLiteral("cam_machines")) {
      return query(asked);
    }
    QJsonObject asking{{QStringLiteral("query"), QStringLiteral("cam_library")}};
    if (!project.isEmpty()) {
      asking.insert(QStringLiteral("project"), project);
    }
    QJsonArray machines;
    for (const QJsonValue& value : query(asking).toObject().value(QStringLiteral("machines")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (text(entry, "library") != library) {
        continue;
      }
      QJsonObject machine =
          query(inLibrary({{QStringLiteral("query"), QStringLiteral("cam_library_machine")},
                           {QStringLiteral("id"), text(entry, "id")}}))
              .toObject()
              .value(QStringLiteral("machine"))
              .toObject();
      machine.insert(QStringLiteral("used_by"), QJsonArray());
      machine.insert(QStringLiteral("version"), entry.value(QStringLiteral("version")));
      machines.append(machine);
    }
    return QJsonObject{{QStringLiteral("machines"), machines}};
  };
  auto refused = std::make_shared<QString>();
  host.run = [run = design.run, inLibrary, refused](const QJsonObject& command, QJsonObject* result) {
    const QString cmd = command.value(QStringLiteral("cmd")).toString();
    QJsonObject sent;
    if (cmd == QStringLiteral("cam_machine_put")) {
      QJsonObject machine = putForm(command.value(QStringLiteral("machine")).toObject());
      machine.remove(QStringLiteral("origin"));
      sent = {{QStringLiteral("cmd"), QStringLiteral("cam_library_put")}, {QStringLiteral("machine"), machine}};
      // An import that must not replace a machine of its id.
      if (command.value(QStringLiteral("new")).toBool()) {
        sent.insert(QStringLiteral("new"), true);
      }
    } else if (cmd == QStringLiteral("cam_machine_delete")) {
      sent = {{QStringLiteral("cmd"), QStringLiteral("cam_library_delete")},
              {QStringLiteral("id"), command.value(QStringLiteral("machine"))}};
    } else if (cmd == QStringLiteral("cam_tool_put")) {
      sent = command;
      sent.insert(QStringLiteral("cmd"), QStringLiteral("cam_library_tool_put"));
    } else if (cmd == QStringLiteral("cam_tool_delete")) {
      sent = command;
      sent.insert(QStringLiteral("cmd"), QStringLiteral("cam_library_tool_delete"));
    } else {
      *refused = CamMachinesDialog::tr("A library takes machines and tools only.");
      qInfo().noquote() << QStringLiteral("CAM machine library: %1 is no library command").arg(cmd);
      return false;
    }
    refused->clear();
    return run(inLibrary(sent), result);
  };
  host.lastError = [lastError = design.lastError, refused] { return refused->isEmpty() ? lastError() : *refused; };
  return host;
}

} // namespace cammachines

using namespace cammachines;

namespace {

QString zoneAxis(int axis, bool lathe) {
  return lathe && axis == 0 ? CamMachinesDialog::tr("X (radius)") : QString(QLatin1Char("XYZ"[axis]));
}

// A turning tool's or boring bar's insert on its holder (mitcad#2502), from
// `cam_tool_shape`'s outline (`[x, z]` polygons from the controlled point):
// drawn with Z to the right and X up, the controlled point marked and the
// axes through it dashed; a boring bar lies below the axis, a left-hand
// tool towards -Z.
class ToolPicture : public QWidget {
public:
  ToolPicture() {
    setObjectName(QStringLiteral("camToolPicture"));
    setMinimumSize(220, 200);
    setToolTip(CamMachinesDialog::tr("The insert on its holder from the controlled point, Z to the right and X up"));
  }

  void setOutline(const QJsonObject& outline) {
    m_insert = polygon(outline.value(QStringLiteral("insert")).toArray());
    m_holder = polygon(outline.value(QStringLiteral("holder")).toArray());
    update();
  }

  bool drawn() const { return !m_insert.isEmpty(); }

protected:
  void paintEvent(QPaintEvent* /*event*/) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.fillRect(rect(), palette().color(QPalette::Base));
    if (m_insert.isEmpty()) {
      painter.setPen(themeColor(ColorRole::TextSecondary, palette()));
      painter.drawText(rect().adjusted(12, 12, -12, -12), Qt::AlignCenter | Qt::TextWordWrap,
                       CamMachinesDialog::tr("Type an insert code, a holder code or the angles to see the tool"));
      return;
    }
    QRectF box = m_insert.boundingRect().united(m_holder.boundingRect()).united(QRectF(-1.0, -1.0, 2.0, 2.0));
    box.adjust(-0.1 * box.width(), -0.1 * box.height(), 0.1 * box.width(), 0.1 * box.height());
    const double scale = std::min(width() / box.width(), height() / box.height());
    // (z, x) to the widget: z to the right, x up, the box centred.
    QTransform transform;
    transform.translate(width() / 2.0, height() / 2.0);
    transform.scale(scale, -scale);
    transform.translate(-box.center().x(), -box.center().y());
    painter.setTransform(transform);
    QPen axes(themeColor(ColorRole::TextSecondary, palette()), 0, Qt::DashLine);
    axes.setCosmetic(true);
    painter.setPen(axes);
    painter.drawLine(QPointF(box.left(), 0.0), QPointF(box.right(), 0.0));
    painter.drawLine(QPointF(0.0, box.top()), QPointF(0.0, box.bottom()));
    QPen edge(themeColor(ColorRole::Text, palette()), 0);
    edge.setCosmetic(true);
    painter.setPen(edge);
    painter.setBrush(palette().color(QPalette::Button));
    painter.drawPolygon(m_holder);
    painter.setBrush(themeColor(ColorRole::TextSecondary, palette()));
    painter.drawPolygon(m_insert);
    // The controlled point.
    painter.setPen(Qt::NoPen);
    painter.setBrush(themeColor(ColorRole::Handle, palette()));
    painter.drawEllipse(QPointF(0.0, 0.0), 3.0 / scale, 3.0 / scale);
  }

private:
  // `[x, z]` points as (z, x).
  static QPolygonF polygon(const QJsonArray& points) {
    QPolygonF out;
    for (const QJsonValue& point : points) {
      const QJsonArray xz = point.toArray();
      out << QPointF(xz.at(1).toDouble(), xz.at(0).toDouble());
    }
    return out;
  }

  QPolygonF m_insert;
  QPolygonF m_holder;
};

QLineEdit* field(const QString& objectName, const QString& shown, const QString& tip = QString()) {
  auto* edit = new QLineEdit(shown);
  edit->setObjectName(objectName);
  if (!tip.isEmpty()) {
    edit->setToolTip(tip);
  }
  return edit;
}

// The fields of a tool (cam_tool_put's `tool`, its values as typed: a
// length with its unit, "6 mm", "0.25 in"; angles in degrees), from a
// tool as the design keeps it (millimetres and degrees); none when
// cancelled. `taken`: the numbers of the machine's other tools. On a
// `lathe` the lathe's tool kinds with their own fields (mitcad#2230): the
// number is the turret station (with the tool's own offset number beside
// it, mitcad#2828), the diameter the holder's size (a boring
// bar's diameter), the flute length the depth of cut, the stick-out the
// overhang; the milling fields are hidden there and keep their values. On
// a lathe that `mills` (a C axis and live tools, mitcad#2067) the milling
// shapes are its live tools too, with their milling fields and the holder
// they sit in on the turret: axial (the face) or radial (the diameter).
//
// A turning tool or boring bar also has its insert and holder (mitcad#2502):
// ISO codes (`CNMG 120408`, `PCLNR 2525 M12`, a boring bar's `S25S-PCLNR
// 12`), the angles and the hand typed over them, and the back angle and a
// picture that `query` (`cam_tool_shape`, the same rules as `cam_tool_put`)
// gives as they are typed. Only what is typed is sent: an empty field is the
// code's value, shown as its placeholder, so that a tool opened again shows
// the same fields and Use Code Values goes back to the codes. The nose
// radius is the insert code's corner radius while its field is empty.
// A lathe tool kept with an offset number of its own (mitcad#2828), for the
// log the UI tests read; nothing for a tool without one.
void logToolOffset(const QString& machine, const QJsonObject& tool) {
  if (tool.contains(QStringLiteral("offset"))) {
    qInfo().noquote() << QStringLiteral("CAM tool offset: %1 T%2 offset %3")
                             .arg(machine)
                             .arg(tool.value(QStringLiteral("number")).toInt())
                             .arg(tool.value(QStringLiteral("offset")).toInt());
  }
}

std::optional<QJsonObject> askTool(QWidget* parent, const QJsonObject& tool, int toolNumber, const QList<int>& taken,
                                   bool lathe, bool mills,
                                   const std::function<QJsonValue(const QJsonObject&)>& query) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camToolDialog"));
  dialog.setWindowTitle(tool.isEmpty() ? CamMachinesDialog::tr("Add Tool") : CamMachinesDialog::tr("Edit Tool"));
  auto* form = new QFormLayout;
  auto* numberBox = new QSpinBox;
  numberBox->setObjectName(QStringLiteral("camToolNumber"));
  numberBox->setRange(1, lathe ? 99 : 999);
  numberBox->setValue(toolNumber);
  numberBox->setToolTip(lathe ? CamMachinesDialog::tr("The turret station the tool sits in, also its offset number unless one is given")
                              : CamMachinesDialog::tr("The tool number, also its place in a tool changer"));
  form->addRow(lathe ? CamMachinesDialog::tr("Turret Station") : CamMachinesDialog::tr("Number"), numberBox);
  // A lathe tool's own offset number beside its station (mitcad#2828), 1 to
  // 99; the lowest step, shown as "Same as station", sends none.
  auto* offsetBox = new QSpinBox;
  offsetBox->setObjectName(QStringLiteral("camToolOffset"));
  offsetBox->setRange(0, 99);
  offsetBox->setSpecialValueText(CamMachinesDialog::tr("Same as station"));
  offsetBox->setValue(tool.value(QStringLiteral("offset")).toInt(0));
  offsetBox->setToolTip(CamMachinesDialog::tr("The controller's offset number for the tool's geometry and wear, 1 to 99"));
  form->addRow(CamMachinesDialog::tr("Offset Number"), offsetBox);
  QLineEdit* name = field(QStringLiteral("camToolName"), text(tool, "name"),
                          lathe ? CamMachinesDialog::tr("Empty: the holder size and the kind")
                                : CamMachinesDialog::tr("Empty: the diameter and the shape"));
  form->addRow(CamMachinesDialog::tr("Name"), name);
  auto* shape = new QComboBox;
  shape->setObjectName(QStringLiteral("camToolShape"));
  QStringList kinds = lathe ? latheKinds() : shapeKinds();
  if (lathe && mills) {
    kinds += shapeKinds();
  }
  // Router bits on a milling machine (mitcad#2604).
  if (!lathe) {
    kinds += QStringLiteral("router");
  }
  for (const QString& kind : std::as_const(kinds)) {
    shape->addItem(shapeName(kind), kind);
  }
  const QJsonObject shapeJson = tool.value(QStringLiteral("shape")).toObject();
  const QString kind = text(shapeJson, "kind").isEmpty() ? kinds.first() : text(shapeJson, "kind");
  shape->setCurrentIndex(std::max(0, static_cast<int>(kinds.indexOf(kind))));
  form->addRow(lathe ? CamMachinesDialog::tr("Kind") : CamMachinesDialog::tr("Shape"), shape);
  // A live tool's holder on the turret (mitcad#2067).
  auto* mount = new QComboBox;
  mount->setObjectName(QStringLiteral("camToolMount"));
  mount->addItem(CamMachinesDialog::tr("Axial: cuts the face"), QStringLiteral("axial"));
  mount->addItem(CamMachinesDialog::tr("Radial: cuts the diameter"), QStringLiteral("radial"));
  // The tilting milling head (mitcad#2319).
  mount->addItem(CamMachinesDialog::tr("B head: tilts to any plane"), QStringLiteral("head"));
  mount->setCurrentIndex(std::max(0, mount->findData(text(tool, "mount"))));
  mount->setToolTip(CamMachinesDialog::tr("How the live tool's holder sits on the turret: along the spindle or across it"));
  form->addRow(CamMachinesDialog::tr("Live Holder"), mount);
  qInfo().noquote() << QStringLiteral("CAM tool dialog: %1 kinds: %2")
                           .arg(lathe ? QStringLiteral("lathe") : QStringLiteral("milling"),
                                kinds.join(QStringLiteral(", ")));
  const auto mm = [&tool](const char* key, const QString& fallback) {
    return tool.contains(QLatin1String(key)) ? plain(numberOf(tool, key)) + QStringLiteral(" mm") : fallback;
  };
  const auto shapeMm = [&shapeJson](const char* key, const QString& fallback) {
    return shapeJson.contains(QLatin1String(key)) ? plain(numberOf(shapeJson, key)) + QStringLiteral(" mm") : fallback;
  };
  // The lathe's insert: nose radius, width, thread angle, outside or in a
  // bore. A tool whose nose radius is its insert code's (mitcad#2502) shows
  // the field empty, the code's radius as its placeholder.
  const QJsonObject insertJson = tool.value(QStringLiteral("insert")).toObject();
  const QJsonObject typedJson = insertJson.value(QStringLiteral("typed")).toObject();
  const bool radiusFromCode =
      !text(insertJson, "insert").isEmpty() && !typedJson.contains(QStringLiteral("nose_radius"));
  const QString defaultNose = QStringLiteral("0.4 mm");
  QLineEdit* noseRadius =
      field(QStringLiteral("camToolNoseRadius"), radiusFromCode ? QString() : shapeMm("nose_radius", defaultNose),
            CamMachinesDialog::tr("The insert's corner radius; 0 for a sharp corner"));
  form->addRow(CamMachinesDialog::tr("Nose Radius"), noseRadius);
  QLineEdit* width = field(QStringLiteral("camToolWidth"), shapeMm("width", QStringLiteral("3 mm")),
                           CamMachinesDialog::tr("The insert's or the blade's width"));
  form->addRow(CamMachinesDialog::tr("Width"), width);
  QLineEdit* threadAngle = field(QStringLiteral("camToolThreadAngle"),
                                 plain(numberOf(shapeJson, "angle", 60.0)) + QStringLiteral(" deg"),
                                 CamMachinesDialog::tr("The thread's included angle: 60 degrees for metric threads"));
  form->addRow(CamMachinesDialog::tr("Thread Angle"), threadAngle);
  // A partial-profile threading insert's tip radius: a standard thread is
  // cut deeper or shallower to suit it; empty: a full-profile insert.
  QLineEdit* threadTip = field(QStringLiteral("camToolThreadTip"), shapeMm("tip_radius", QString()),
                               CamMachinesDialog::tr("A partial-profile insert's tip radius, for a standard thread's "
                                                     "depth; empty: full profile"));
  threadTip->setPlaceholderText(CamMachinesDialog::tr("Full profile"));
  form->addRow(CamMachinesDialog::tr("Tip Radius"), threadTip);
  auto* inside = new QCheckBox(CamMachinesDialog::tr("Cuts in a bore"));
  inside->setObjectName(QStringLiteral("camToolInside"));
  inside->setChecked(shapeJson.value(QStringLiteral("inside")).toBool());
  inside->setToolTip(CamMachinesDialog::tr("An insert for the inside of a bore rather than the outside"));
  form->addRow(QString(), inside);
  // A turning tool's or boring bar's insert and holder (mitcad#2502), beside
  // the form: the codes, the angles and hand typed over them, the back angle
  // and the picture.
  auto* insertPage = new QWidget;
  insertPage->setObjectName(QStringLiteral("camToolInsertPage"));
  auto* insertLayout = new QVBoxLayout(insertPage);
  insertLayout->setContentsMargins(0, 0, 0, 0);
  insertLayout->addWidget(new SectionTitle(CamMachinesDialog::tr("Insert and holder")));
  auto* insertForm = new QFormLayout;
  insertLayout->addLayout(insertForm);
  QLineEdit* insertCode =
      field(QStringLiteral("camToolInsertCode"), text(insertJson, "insert"),
            CamMachinesDialog::tr("The insert's ISO code: its shape, size and corner radius"));
  insertCode->setPlaceholderText(QStringLiteral("CNMG 120408"));
  insertForm->addRow(CamMachinesDialog::tr("Insert Code"), insertCode);
  QLineEdit* holderCode =
      field(QStringLiteral("camToolHolderCode"), text(insertJson, "holder"),
            CamMachinesDialog::tr("The holder's ISO code, or a boring bar's such as S25S-PCLNR 12"));
  holderCode->setPlaceholderText(QStringLiteral("PCLNR 2525 M12"));
  insertForm->addRow(CamMachinesDialog::tr("Holder Code"), holderCode);
  // Only typed angles fill their fields; the codes' values are placeholders.
  const auto typedAngle = [&typedJson](const char* key) {
    return typedJson.contains(QLatin1String(key)) ? plain(numberOf(typedJson, key)) : QString();
  };
  QLineEdit* tipAngle = field(QStringLiteral("camToolTipAngle"), typedAngle("tip_angle"),
                              CamMachinesDialog::tr("The insert's tip angle in degrees; empty: the insert code's"));
  insertForm->addRow(CamMachinesDialog::tr("Insert Angle"), tipAngle);
  QLineEdit* approachAngle =
      field(QStringLiteral("camToolApproachAngle"), typedAngle("approach_angle"),
            CamMachinesDialog::tr("From the feed direction to the side cutting edge, in degrees; empty: the holder code's"));
  insertForm->addRow(CamMachinesDialog::tr("Approach Angle"), approachAngle);
  auto* hand = new QComboBox;
  hand->setObjectName(QStringLiteral("camToolHand"));
  hand->addItem(CamMachinesDialog::tr("From the holder code"), QString());
  hand->addItem(CamMachinesDialog::tr("Right hand"), QStringLiteral("right"));
  hand->addItem(CamMachinesDialog::tr("Left hand"), QStringLiteral("left"));
  hand->addItem(CamMachinesDialog::tr("Neutral"), QStringLiteral("neutral"));
  hand->setCurrentIndex(std::max(0, hand->findData(text(typedJson, "hand"))));
  hand->setToolTip(CamMachinesDialog::tr("Which way the holder lies along the spindle; right hand without a holder code"));
  insertForm->addRow(CamMachinesDialog::tr("Hand"), hand);
  auto* backAngle = new QLabel;
  backAngle->setObjectName(QStringLiteral("camToolBackAngle"));
  backAngle->setWordWrap(true);
  backAngle->setToolTip(
      CamMachinesDialog::tr("The steepest wall falling towards the chuck that the tool can follow down"));
  insertForm->addRow(CamMachinesDialog::tr("Back Angle"), backAngle);
  auto* useCodes = new QPushButton(CamMachinesDialog::tr("Use Code Values"));
  useCodes->setObjectName(QStringLiteral("camToolUseCodes"));
  useCodes->setAutoDefault(false);
  useCodes->setToolTip(CamMachinesDialog::tr("Clears the typed angles, hand and nose radius so that the codes' values apply"));
  insertForm->addRow(QString(), useCodes);
  auto* picture = new ToolPicture;
  insertLayout->addWidget(picture, 1);
  auto* diameterLabel = new QLabel(CamMachinesDialog::tr("Diameter"));
  QLineEdit* diameter = field(QStringLiteral("camToolDiameter"),
                              mm("diameter", lathe ? QStringLiteral("20 mm") : QStringLiteral("6 mm")),
                              CamMachinesDialog::tr("The cutting diameter; a length with its unit"));
  form->addRow(diameterLabel, diameter);
  QLineEdit* corner = field(QStringLiteral("camToolCorner"),
                            shapeJson.contains(QStringLiteral("corner_radius"))
                                ? plain(numberOf(shapeJson, "corner_radius")) + QStringLiteral(" mm")
                                : QStringLiteral("1 mm"));
  form->addRow(CamMachinesDialog::tr("Corner Radius"), corner);
  QLineEdit* point = field(QStringLiteral("camToolPointAngle"),
                           plain(numberOf(shapeJson, "point_angle", 118.0)) + QStringLiteral(" deg"));
  form->addRow(CamMachinesDialog::tr("Point Angle"), point);
  QLineEdit* angle = field(QStringLiteral("camToolAngle"),
                           plain(numberOf(shapeJson, "angle", kind == QStringLiteral("engraver") ? 30.0 : 90.0)) +
                               QStringLiteral(" deg"),
                           CamMachinesDialog::tr("The included angle of the cutting end"));
  form->addRow(CamMachinesDialog::tr("Angle"), angle);
  QLineEdit* tip = field(QStringLiteral("camToolTip"), plain(numberOf(shapeJson, "tip_diameter")) + QStringLiteral(" mm"));
  form->addRow(CamMachinesDialog::tr("Tip Diameter"), tip);
  // A router bit's profile and sizes (mitcad#2604; commands.md, "Router
  // Edge and router bits"): the model keeps them as the shape's `bit`.
  const QJsonObject bitJson = shapeJson.value(QStringLiteral("bit")).toObject();
  const QString bitProfile = text(bitJson, "profile");
  auto* routerProfile = new QComboBox;
  routerProfile->setObjectName(QStringLiteral("camToolRouterProfile"));
  QStringList profiles = routerProfiles();
  if (bitProfile == QStringLiteral("custom")) {
    profiles += bitProfile;
  }
  for (const QString& profile : std::as_const(profiles)) {
    routerProfile->addItem(routerProfileName(profile), profile);
  }
  routerProfile->setCurrentIndex(std::max(0, static_cast<int>(profiles.indexOf(bitProfile.isEmpty()
                                                                                  ? QStringLiteral("roundover")
                                                                                  : bitProfile))));
  routerProfile->setToolTip(CamMachinesDialog::tr("The shape the bit cuts"));
  form->addRow(CamMachinesDialog::tr("Profile"), routerProfile);
  const auto bitMm = [&bitJson](const char* key, const QString& fallback) {
    return bitJson.contains(QLatin1String(key)) ? plain(numberOf(bitJson, key)) + QStringLiteral(" mm") : fallback;
  };
  QLineEdit* routerRadius = field(QStringLiteral("camToolRouterRadius"), bitMm("radius", QStringLiteral("6 mm")),
                                  CamMachinesDialog::tr("A roundover's, cove's, ogee's or bead's radius"));
  form->addRow(CamMachinesDialog::tr("Profile Radius"), routerRadius);
  QLineEdit* routerAngle =
      field(QStringLiteral("camToolRouterAngle"),
            bitJson.contains(QStringLiteral("angle")) ? plain(numberOf(bitJson, "angle")) + QStringLiteral(" deg")
                                                      : QString(),
            CamMachinesDialog::tr("A dovetail's or chamfer's side from the axis; empty: 14 or 45 degrees"));
  form->addRow(CamMachinesDialog::tr("Side Angle"), routerAngle);
  QLineEdit* routerQuirk = field(QStringLiteral("camToolRouterQuirk"), bitMm("quirk", QStringLiteral("1 mm")),
                                 CamMachinesDialog::tr("A bead's step into the faces beside its round"));
  form->addRow(CamMachinesDialog::tr("Quirk"), routerQuirk);
  QLineEdit* routerBearing = field(QStringLiteral("camToolRouterBearing"), bitMm("bearing", QStringLiteral("12.7 mm")),
                                   CamMachinesDialog::tr("The bearing's diameter; 0 for a bit without one"));
  form->addRow(CamMachinesDialog::tr("Bearing Diameter"), routerBearing);
  QLineEdit* shank = field(QStringLiteral("camToolShank"), mm("shank_diameter", QString()),
                           CamMachinesDialog::tr("Empty: the same as the cutting diameter"));
  form->addRow(CamMachinesDialog::tr("Shank Diameter"), shank);
  QLineEdit* flutes =
      field(QStringLiteral("camToolFluteLength"), mm("flute_length", QString()),
            lathe ? CamMachinesDialog::tr("The deepest cut in one pass; empty: 4 mm, grooving 5 mm, parting 25 mm")
                  : CamMachinesDialog::tr("The deepest cut in one pass; empty: three diameters"));
  form->addRow(lathe ? CamMachinesDialog::tr("Depth of Cut") : CamMachinesDialog::tr("Flute Length"), flutes);
  QLineEdit* length =
      field(QStringLiteral("camToolStickOut"), mm("length", QString()),
            lathe ? CamMachinesDialog::tr("How far the tool reaches out of the turret; empty: the depth of cut and 5 mm")
                  : CamMachinesDialog::tr("From the holder to the tip; empty: the flutes and 5 mm"));
  form->addRow(lathe ? CamMachinesDialog::tr("Overhang") : CamMachinesDialog::tr("Stick-Out"), length);
  auto* count = new QSpinBox;
  count->setObjectName(QStringLiteral("camToolFlutes"));
  count->setRange(1, 16);
  count->setValue(tool.value(QStringLiteral("flutes")).toInt(2));
  form->addRow(CamMachinesDialog::tr("Flutes"), count);
  QLineEdit* holder = field(QStringLiteral("camToolHolder"), text(tool, "holder"),
                            CamMachinesDialog::tr("The holder of the spindle the tool sits in, by its name"));
  form->addRow(CamMachinesDialog::tr("Holder"), holder);
  const QJsonObject cutting = tool.value(QStringLiteral("cutting")).toObject();
  QLineEdit* rpm = field(QStringLiteral("camToolRpm"),
                         cutting.isEmpty() ? QString() : plain(numberOf(cutting, "spindle_rpm")),
                         CamMachinesDialog::tr("Revolutions per minute; empty: no defaults for the operations"));
  form->addRow(CamMachinesDialog::tr("Spindle Speed (rpm)"), rpm);
  QLineEdit* feed = field(QStringLiteral("camToolFeed"),
                          cutting.isEmpty() ? QString() : plain(numberOf(cutting, "feed")) + QStringLiteral(" mm"),
                          CamMachinesDialog::tr("A length per minute: 1200 mm or 40 in"));
  form->addRow(CamMachinesDialog::tr("Feed per Minute"), feed);
  QLineEdit* plunge = field(QStringLiteral("camToolPlunge"),
                            cutting.isEmpty() ? QString() : plain(numberOf(cutting, "plunge_feed")) + QStringLiteral(" mm"),
                            CamMachinesDialog::tr("A length per minute, for plunges and ramps"));
  form->addRow(CamMachinesDialog::tr("Plunge Feed per Minute"), plunge);
  auto* message = new QLabel;
  message->setObjectName(QStringLiteral("camToolMessage"));
  message->setWordWrap(true);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  auto* layout = new QVBoxLayout(&dialog);
  auto* columns = new QHBoxLayout;
  columns->addLayout(form);
  columns->addWidget(insertPage, 1);
  layout->addLayout(columns);
  layout->addWidget(message);
  layout->addWidget(buttons);
  // A lathe's tools have no shank, flutes, spindle holder or speeds and
  // feeds per minute here (the turning operations set their own); a value
  // a tool already has is kept.
  // A live tool on a lathe (mitcad#2067) has a milling tool's shank,
  // flutes and speeds and feeds, and its holder on the turret.
  form->setRowVisible(holder, !lathe);
  // The insert and holder as `cam_tool_put` takes them (mitcad#2502): what
  // is typed only; an angle that is a plain number as a number (degrees).
  const auto insertOut = [insertCode, holderCode, tipAngle, approachAngle, hand] {
    QJsonObject out;
    for (const auto& [key, edit] : {std::pair<const char*, QLineEdit*>{"insert", insertCode},
                                    std::pair<const char*, QLineEdit*>{"holder", holderCode}}) {
      if (!edit->text().trimmed().isEmpty()) {
        out.insert(QLatin1String(key), edit->text().trimmed());
      }
    }
    for (const auto& [key, edit] : {std::pair<const char*, QLineEdit*>{"tip_angle", tipAngle},
                                    std::pair<const char*, QLineEdit*>{"approach_angle", approachAngle}}) {
      const QString typed = edit->text().trimmed();
      if (!typed.isEmpty()) {
        bool ok = false;
        const double degrees = typed.toDouble(&ok);
        out.insert(QLatin1String(key), ok ? QJsonValue(degrees) : QJsonValue(typed));
      }
    }
    if (!hand->currentData().toString().isEmpty()) {
      out.insert(QStringLiteral("hand"), hand->currentData().toString());
    }
    return out;
  };
  // A new tool's nose radius stays the default until it is edited; an
  // insert code typed meanwhile takes its place with the code's radius.
  auto noseDefault = std::make_shared<bool>(tool.isEmpty());
  QObject::connect(noseRadius, &QLineEdit::textEdited, &dialog, [noseDefault] { *noseDefault = false; });
  // The back angle, the picture and the codes' values as placeholders, from
  // the model as the fields change.
  const auto geometryChanged = [=] {
    const QString now = shape->currentData().toString();
    if (!lathe || (now != QStringLiteral("turning") && now != QStringLiteral("boring"))) {
      return;
    }
    const bool hasCode = !insertCode->text().trimmed().isEmpty();
    if (*noseDefault) {
      const QSignalBlocker blocker(noseRadius);
      if (hasCode && noseRadius->text().trimmed() == defaultNose) {
        noseRadius->clear();
      } else if (!hasCode && noseRadius->text().trimmed().isEmpty()) {
        noseRadius->setText(defaultNose);
      }
    }
    const QJsonObject out = insertOut();
    tipAngle->setPlaceholderText(QString());
    approachAngle->setPlaceholderText(QString());
    noseRadius->setPlaceholderText(QString());
    if (out.isEmpty() || !query) {
      backAngle->setText(CamMachinesDialog::tr("Type an insert code, a holder code or the angles"));
      picture->setOutline(QJsonObject());
      return;
    }
    QJsonObject shapeOut{{QStringLiteral("kind"), now}};
    if (!noseRadius->text().trimmed().isEmpty()) {
      shapeOut.insert(QStringLiteral("nose_radius"), noseRadius->text().trimmed());
    }
    const QString size = diameter->text().trimmed();
    const QJsonObject asked{
        {QStringLiteral("query"), QStringLiteral("cam_tool_shape")},
        {QStringLiteral("tool"), QJsonObject{{QStringLiteral("number"), 1},
                                             {QStringLiteral("shape"), shapeOut},
                                             {QStringLiteral("diameter"), size.isEmpty() ? QStringLiteral("20 mm") : size},
                                             {QStringLiteral("insert"), out}}}};
    try {
      const QJsonObject answer = query(asked).toObject();
      const QJsonObject kept =
          answer.value(QStringLiteral("tool")).toObject().value(QStringLiteral("insert")).toObject();
      tipAngle->setPlaceholderText(plain(numberOf(kept, "tip_angle")));
      approachAngle->setPlaceholderText(plain(numberOf(kept, "approach_angle")));
      const QJsonObject code = answer.value(QStringLiteral("insert")).toObject();
      if (!code.isEmpty()) {
        noseRadius->setPlaceholderText(CamMachinesDialog::tr("%1 mm from the insert code")
                                           .arg(plain(numberOf(code, "nose_radius"))));
      }
      backAngle->setText(CamMachinesDialog::tr("%1°").arg(plain(numberOf(answer, "back_angle"))));
      picture->setOutline(answer.value(QStringLiteral("outline")).toObject());
    } catch (const std::exception& e) {
      backAngle->setText(modelMessage(userText(QString::fromUtf8(e.what()))));
      picture->setOutline(QJsonObject());
    }
  };
  for (QLineEdit* edit : {insertCode, holderCode, tipAngle, approachAngle, noseRadius, diameter}) {
    QObject::connect(edit, &QLineEdit::textChanged, &dialog, geometryChanged);
  }
  QObject::connect(hand, &QComboBox::currentIndexChanged, &dialog, geometryChanged);
  QObject::connect(useCodes, &QPushButton::clicked, &dialog, [=] {
    tipAngle->clear();
    approachAngle->clear();
    hand->setCurrentIndex(0);
    if (!insertCode->text().trimmed().isEmpty()) {
      noseRadius->clear();
    }
    geometryChanged();
  });
  const auto shapeChanged = [form, shape, corner, point, angle, tip, noseRadius, width, threadAngle, threadTip, inside,
                             diameterLabel, diameter, lathe, mount, shank, count, rpm, feed, plunge, insertPage,
                             offsetBox, geometryChanged, routerProfile, routerRadius, routerAngle, routerQuirk,
                             routerBearing] {
    const QString now = shape->currentData().toString();
    const bool milling = !lathe || shapeKinds().contains(now);
    // A router bit's rows (mitcad#2604); a profile sized by its radius or
    // points has the bit's own diameter.
    const bool router = !lathe && now == QStringLiteral("router");
    const QString profile = routerProfile->currentData().toString();
    form->setRowVisible(routerProfile, router);
    form->setRowVisible(routerRadius, router && routerByRadius(profile));
    form->setRowVisible(routerAngle,
                        router && (profile == QStringLiteral("dovetail") || profile == QStringLiteral("chamfer")));
    form->setRowVisible(routerQuirk, router && profile == QStringLiteral("bead"));
    form->setRowVisible(routerBearing, router);
    form->setRowVisible(diameter, !(router && (routerByRadius(profile) || profile == QStringLiteral("custom"))));
    for (QWidget* row : {static_cast<QWidget*>(shank), static_cast<QWidget*>(count), static_cast<QWidget*>(rpm),
                         static_cast<QWidget*>(feed), static_cast<QWidget*>(plunge)}) {
      form->setRowVisible(row, milling);
    }
    form->setRowVisible(mount, lathe && milling);
    form->setRowVisible(offsetBox, lathe && !milling);
    form->setRowVisible(corner, milling && now == QStringLiteral("bull"));
    form->setRowVisible(point, milling && now == QStringLiteral("drill"));
    const bool angled = milling && (now == QStringLiteral("chamfer") || now == QStringLiteral("engraver"));
    form->setRowVisible(angle, angled);
    form->setRowVisible(tip, angled);
    const bool grooving = now == QStringLiteral("grooving");
    const bool threading = now == QStringLiteral("threading");
    const bool boring = now == QStringLiteral("boring");
    form->setRowVisible(noseRadius, lathe && (now == QStringLiteral("turning") || boring || grooving));
    form->setRowVisible(width, lathe && (grooving || now == QStringLiteral("parting")));
    form->setRowVisible(threadAngle, lathe && threading);
    form->setRowVisible(threadTip, lathe && threading);
    form->setRowVisible(inside, lathe && (grooving || threading));
    insertPage->setVisible(lathe && (now == QStringLiteral("turning") || boring));
    geometryChanged();
    if (milling) {
      diameterLabel->setText(CamMachinesDialog::tr("Diameter"));
      diameter->setToolTip(CamMachinesDialog::tr("The cutting diameter; a length with its unit"));
    } else if (boring) {
      diameterLabel->setText(CamMachinesDialog::tr("Bar Diameter"));
      diameter->setToolTip(CamMachinesDialog::tr("The bar's diameter: it must fit the stock's bore"));
    } else {
      diameterLabel->setText(CamMachinesDialog::tr("Holder Size"));
      diameter->setToolTip(CamMachinesDialog::tr("The holder's size, for the tool's default name"));
    }
  };
  QObject::connect(shape, &QComboBox::currentIndexChanged, &dialog, shapeChanged);
  QObject::connect(routerProfile, &QComboBox::currentIndexChanged, &dialog, shapeChanged);
  shapeChanged();
  QJsonObject result;
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
    if (taken.contains(numberBox->value())) {
      message->setText(CamMachinesDialog::tr("Another tool has the number %1.").arg(numberBox->value()));
      return;
    }
    const QString chosen = shape->currentData().toString();
    // A milling tool or a drill on a lathe: a live tool (mitcad#2067).
    const bool liveTool = lathe && shapeKinds().contains(chosen);
    // A router bit sized by its radius or points has its own diameter
    // (mitcad#2604): the model takes 0 as the bit's.
    const QString profile = routerProfile->currentData().toString();
    const bool ownDiameter = chosen == QStringLiteral("router") &&
                             (routerByRadius(profile) || profile == QStringLiteral("custom"));
    if (!ownDiameter && diameter->text().trimmed().isEmpty()) {
      message->setText(!lathe || liveTool                  ? CamMachinesDialog::tr("Type the tool's diameter.")
                       : chosen == QStringLiteral("boring") ? CamMachinesDialog::tr("Type the bar's diameter.")
                                                            : CamMachinesDialog::tr("Type the holder's size."));
      return;
    }
    if (lathe && (chosen == QStringLiteral("grooving") || chosen == QStringLiteral("parting")) &&
        width->text().trimmed().isEmpty()) {
      message->setText(CamMachinesDialog::tr("Type the insert's width."));
      return;
    }
    const bool anyCutting = !rpm->text().trimmed().isEmpty() || !feed->text().trimmed().isEmpty() ||
                            !plunge->text().trimmed().isEmpty();
    const bool allCutting = !rpm->text().trimmed().isEmpty() && !feed->text().trimmed().isEmpty() &&
                            !plunge->text().trimmed().isEmpty();
    if (anyCutting && !allCutting) {
      message->setText(CamMachinesDialog::tr("Type the spindle speed, the feed and the plunge feed, or none of them."));
      return;
    }
    QJsonObject shapeOut{{QStringLiteral("kind"), chosen}};
    const auto typed = [&shapeOut](const char* key, const QLineEdit* edit) {
      if (!edit->text().trimmed().isEmpty()) {
        shapeOut.insert(QLatin1String(key), edit->text().trimmed());
      }
    };
    if (lathe && !liveTool) {
      if (chosen == QStringLiteral("turning") || chosen == QStringLiteral("boring")) {
        typed("nose_radius", noseRadius);
      } else if (chosen == QStringLiteral("grooving")) {
        typed("width", width);
        typed("nose_radius", noseRadius);
        shapeOut.insert(QStringLiteral("inside"), inside->isChecked());
      } else if (chosen == QStringLiteral("parting")) {
        typed("width", width);
      } else if (chosen == QStringLiteral("threading")) {
        typed("angle", threadAngle);
        typed("tip_radius", threadTip);
        shapeOut.insert(QStringLiteral("inside"), inside->isChecked());
      }
    } else if (chosen == QStringLiteral("bull")) {
      shapeOut.insert(QStringLiteral("corner_radius"), corner->text().trimmed());
    } else if (chosen == QStringLiteral("drill")) {
      shapeOut.insert(QStringLiteral("point_angle"), point->text().trimmed());
    } else if (chosen == QStringLiteral("chamfer") || chosen == QStringLiteral("engraver")) {
      shapeOut.insert(QStringLiteral("angle"), angle->text().trimmed());
      shapeOut.insert(QStringLiteral("tip_diameter"), tip->text().trimmed());
    } else if (chosen == QStringLiteral("router")) {
      // The profile's own sizes only; a custom profile keeps its points.
      shapeOut.insert(QStringLiteral("profile"), profile);
      if (routerByRadius(profile)) {
        typed("radius", routerRadius);
      }
      if (profile == QStringLiteral("dovetail") || profile == QStringLiteral("chamfer")) {
        typed("angle", routerAngle);
      }
      if (profile == QStringLiteral("bead")) {
        typed("quirk", routerQuirk);
      }
      typed("bearing", routerBearing);
      if (profile == QStringLiteral("custom")) {
        shapeOut.insert(QStringLiteral("points"), bitJson.value(QStringLiteral("points")));
      }
    }
    result = QJsonObject{{QStringLiteral("number"), numberBox->value()},
                         {QStringLiteral("shape"), shapeOut},
                         {QStringLiteral("diameter"), ownDiameter ? QStringLiteral("0") : diameter->text().trimmed()},
                         {QStringLiteral("flutes"), count->value()}};
    if (!name->text().trimmed().isEmpty()) {
      result.insert(QStringLiteral("name"), name->text().trimmed());
    }
    for (const auto& [key, edit] : {std::pair<const char*, QLineEdit*>{"shank_diameter", shank},
                                    std::pair<const char*, QLineEdit*>{"flute_length", flutes},
                                    std::pair<const char*, QLineEdit*>{"length", length}}) {
      if (!edit->text().trimmed().isEmpty()) {
        result.insert(QLatin1String(key), edit->text().trimmed());
      }
    }
    if (liveTool) {
      result.insert(QStringLiteral("mount"), mount->currentData().toString());
    }
    // A lathe tool's own offset number (mitcad#2828); none: the station's.
    if (lathe && !liveTool && offsetBox->value() > 0) {
      result.insert(QStringLiteral("offset"), offsetBox->value());
    }
    // A turning tool's or boring bar's insert and holder (mitcad#2502).
    if (lathe && (chosen == QStringLiteral("turning") || chosen == QStringLiteral("boring"))) {
      const QJsonObject insertFields = insertOut();
      if (!insertFields.isEmpty()) {
        result.insert(QStringLiteral("insert"), insertFields);
      }
    }
    if (!holder->text().trimmed().isEmpty()) {
      result.insert(QStringLiteral("holder"), holder->text().trimmed());
    }
    if (allCutting) {
      bool ok = false;
      const double speed = rpm->text().trimmed().toDouble(&ok);
      result.insert(QStringLiteral("cutting"),
                    QJsonObject{{QStringLiteral("spindle_rpm"), ok ? QJsonValue(speed) : QJsonValue(rpm->text().trimmed())},
                                {QStringLiteral("feed"), feed->text().trimmed()},
                                {QStringLiteral("plunge_feed"), plunge->text().trimmed()}});
    }
    dialog.accept();
  });
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }
  return result;
}

// A row of the tool table, sorted by a column's value (kSortRole: 10 mm
// after 9 mm), else its text, else the tool's number.
class ToolRow : public QTreeWidgetItem {
public:
  using QTreeWidgetItem::QTreeWidgetItem;

  bool operator<(const QTreeWidgetItem& other) const override {
    const int column = treeWidget() != nullptr ? treeWidget()->sortColumn() : 0;
    const QVariant mine = data(column, kSortRole);
    const QVariant theirs = other.data(column, kSortRole);
    if (mine.isValid() != theirs.isValid()) {
      return mine.isValid(); // values before empty cells
    }
    if (mine.isValid() && mine.toDouble() != theirs.toDouble()) {
      return mine.toDouble() < theirs.toDouble();
    }
    if (!mine.isValid()) {
      const int order = QString::localeAwareCompare(text(column), other.text(column));
      if (order != 0) {
        return order < 0;
      }
    }
    return data(0, Qt::UserRole).toInt() < other.data(0, Qt::UserRole).toInt();
  }
};

} // namespace

CamMachinesDialog::CamMachinesDialog(Host host, QWidget* parent)
    : QDialog(parent), m_host(host.library.isEmpty() ? host : libraryHost(host)), m_design(std::move(host)) {
  m_design.library.clear();
  setObjectName(inLibrary() ? QStringLiteral("camMachineLibraryDialog") : QStringLiteral("camMachinesDialog"));
  setWindowTitle(inLibrary() ? tr("Machine Library") : tr("Machines and Tools"));
  auto* layout = new QHBoxLayout(this);
  // The machines beside their tools, the split remembered.
  auto* split = new QSplitter(Qt::Horizontal);
  split->setObjectName(QStringLiteral("camMachinesSplit"));
  split->setChildrenCollapsible(false);
  layout->addWidget(split);
  auto* leftWidget = new QWidget;
  auto* left = new QVBoxLayout(leftWidget);
  left->setContentsMargins(0, 0, 0, 0);
  if (inLibrary()) {
    // Which library the window edits: yours, or the project's when the
    // design (or the window) is in a project.
    auto* choiceRow = new QHBoxLayout;
    auto* choiceLabel = new QLabel(tr("Library:"));
    m_libraryChoice = new QComboBox;
    m_libraryChoice->setObjectName(QStringLiteral("camLibraryChoice"));
    m_libraryChoice->setToolTip(tr("The machine library this window edits"));
    m_libraryChoice->addItem(tr("My library"), QStringLiteral("user"));
    if (!m_design.projectFolder.isEmpty()) {
      m_libraryChoice->addItem(tr("This project"), QStringLiteral("project"));
    }
    m_libraryChoice->setCurrentIndex(std::max(0, m_libraryChoice->findData(m_host.library)));
    choiceLabel->setBuddy(m_libraryChoice);
    choiceRow->addWidget(choiceLabel);
    choiceRow->addWidget(m_libraryChoice, 1);
    left->addLayout(choiceRow);
    connect(m_libraryChoice, &QComboBox::currentIndexChanged, this,
            [this] { switchLibrary(m_libraryChoice->currentData().toString()); });
  }
  m_listLabel = new QLabel;
  left->addWidget(m_listLabel);
  m_list = new QListWidget;
  m_list->setObjectName(QStringLiteral("camMachineList"));
  m_list->setToolTip(tr("Drag tools onto a machine to copy them there; hold Shift to move them"));
  // Tools dropped from the table (eventFilter).
  m_list->setAcceptDrops(true);
  m_list->viewport()->setAcceptDrops(true);
  m_list->viewport()->installEventFilter(this);
  left->addWidget(m_list, 1);
  const auto button = [this](const char* objectName, const QString& label, const QString& tip, auto slot) {
    auto* b = new QPushButton(label);
    b->setObjectName(QString::fromLatin1(objectName));
    b->setToolTip(tip);
    b->setAutoDefault(false);
    connect(b, &QPushButton::clicked, this, slot);
    return b;
  };
  left->addWidget(button("camNewMachine", tr("New Machine…"),
                         inLibrary() ? tr("Adds a machine to the library") : tr("Adds a machine to the design"),
                         [this] { newMachine(); }));
  m_editMachine = button("camEditMachine", tr("Edit Machine…"), tr("Changes machine settings and keep-out zones"),
                         [this] { editMachine(); });
  left->addWidget(m_editMachine);
  m_deleteMachine = button("camDeleteMachine", tr("Delete Machine"),
                           inLibrary() ? tr("Takes the machine out of the library")
                                       : tr("Takes the machine out of the design"),
                           [this] { deleteMachine(); });
  left->addWidget(m_deleteMachine);
  if (inLibrary()) {
    m_duplicateMachine = button("camDuplicateMachine", tr("Duplicate Machine"),
                                tr("Adds a copy of the machine with its tools to the library"),
                                [this] { duplicateMachine(); });
    left->addWidget(m_duplicateMachine);
    m_addToDesign = button("camAddToDesign", tr("Add to Design"),
                           tr("Copies the machine with its tools and zones into the design"), [this] { addToDesign(); });
    // Without a design there is none to add it to.
    m_addToDesign->setVisible(m_design.design);
    left->addWidget(m_addToDesign);
  }
  auto* importButton = button("camImportMachine", tr("Import from Library…"),
                              tr("Copies a machine with its tools and zones from your or the project's library"),
                              [this] { importMachine(); });
  left->addWidget(importButton);
  m_saveMachine = new QPushButton(tr("Save to Library"));
  m_saveMachine->setObjectName(QStringLiteral("camSaveMachine"));
  m_saveMachine->setToolTip(tr("Writes the machine with its tools and zones to your or the project's library"));
  m_saveMachine->setAutoDefault(false);
  auto* saveMenu = new QMenu(m_saveMachine);
  connect(saveMenu->addAction(tr("My library")), &QAction::triggered, this, [this] { saveMachine(QStringLiteral("user")); });
  QAction* project = saveMenu->addAction(tr("This project"));
  project->setEnabled(!m_host.projectFolder.isEmpty());
  connect(project, &QAction::triggered, this, [this] { saveMachine(QStringLiteral("project")); });
  m_saveMachine->setMenu(saveMenu);
  left->addWidget(m_saveMachine);
  // The machine libraries edited in place (mitcad#2839).
  auto* libraryButton = new QPushButton(tr("Library…"));
  libraryButton->setObjectName(QStringLiteral("camMachineLibrary"));
  libraryButton->setToolTip(tr("Edits the machines and tools of your or the project's library"));
  libraryButton->setAutoDefault(false);
  auto* libraryMenu = new QMenu(libraryButton);
  QAction* userLibrary = libraryMenu->addAction(tr("My library"));
  userLibrary->setObjectName(QStringLiteral("camOpenUserLibrary"));
  connect(userLibrary, &QAction::triggered, this, [this] { openLibrary(QStringLiteral("user")); });
  QAction* projectLibrary = libraryMenu->addAction(tr("This project"));
  projectLibrary->setObjectName(QStringLiteral("camOpenProjectLibrary"));
  projectLibrary->setEnabled(!m_host.projectFolder.isEmpty());
  connect(projectLibrary, &QAction::triggered, this, [this] { openLibrary(QStringLiteral("project")); });
  libraryButton->setMenu(libraryMenu);
  left->addWidget(libraryButton);
  // A library window's machines are in the library already.
  importButton->setVisible(!inLibrary());
  m_saveMachine->setVisible(!inLibrary());
  libraryButton->setVisible(!inLibrary());
  // The machine New Setup starts with in every design (mitcad#2805); in
  // your library's window the entry itself.
  m_default = new QCheckBox(tr("Default for new setups"));
  m_default->setObjectName(QStringLiteral("camDefaultMachine"));
  m_default->setToolTip(inLibrary() ? tr("New setups start with this machine of your library, copied into each design")
                                    : tr("New setups start with this machine, saved to your library and copied into "
                                         "each design"));
  connect(m_default, &QCheckBox::toggled, this, [this](bool on) { setDefault(on); });
  left->addWidget(m_default);
  split->addWidget(leftWidget);

  auto* rightWidget = new QWidget;
  auto* right = new QVBoxLayout(rightWidget);
  right->setContentsMargins(0, 0, 0, 0);
  m_summary = new QLabel;
  m_summary->setObjectName(QStringLiteral("camMachineSummary"));
  m_summary->setWordWrap(true);
  right->addWidget(m_summary);
  // Search and filter: words found in any column, and one shape or kind.
  auto* findRow = new QHBoxLayout;
  m_search = new QLineEdit;
  m_search->setObjectName(QStringLiteral("camToolSearch"));
  m_search->setPlaceholderText(tr("Search tools: number, name, holder, size…"));
  m_search->setToolTip(tr("Shows the tools with all these words in their number, name, shape, sizes or holder (Ctrl+F)"));
  m_search->setClearButtonEnabled(true);
  findRow->addWidget(m_search, 1);
  m_shapeFilter = new QComboBox;
  m_shapeFilter->setObjectName(QStringLiteral("camToolShapeFilter"));
  m_shapeFilter->setToolTip(tr("Shows the tools of one shape only"));
  m_shapeFilter->setSizeAdjustPolicy(QComboBox::AdjustToContents);
  findRow->addWidget(m_shapeFilter);
  m_count = new QLabel;
  m_count->setObjectName(QStringLiteral("camToolCount"));
  findRow->addWidget(m_count);
  right->addLayout(findRow);
  m_tools = new QTreeWidget;
  m_tools->setObjectName(QStringLiteral("camToolTable"));
  m_tools->setRootIsDecorated(false);
  m_tools->setUniformRowHeights(true);
  m_tools->setAlternatingRowColors(true);
  // Several tools at once (Shift, Ctrl), sorted by a click on a heading.
  m_tools->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_tools->setSortingEnabled(true);
  m_tools->sortByColumn(0, Qt::AscendingOrder);
  // Dragged onto a machine in the list (copied there, moved with Shift).
  m_tools->setDragEnabled(true);
  m_tools->setDragDropMode(QAbstractItemView::DragOnly);
  m_tools->setDefaultDropAction(Qt::CopyAction);
  m_tools->setContextMenuPolicy(Qt::CustomContextMenu);
  // A table of tools: rows without children.
  panel::setCompactIndentation(m_tools, panel::Indent::Flat);
  m_tools->header()->setStretchLastSection(true);
  m_tools->header()->setSectionsMovable(true);
  m_tools->header()->setContextMenuPolicy(Qt::CustomContextMenu);
  m_tools->header()->setToolTip(tr("Click a heading to sort; right-click to choose the columns"));
  right->addWidget(m_tools, 1);
  m_status = new QLabel;
  m_status->setObjectName(QStringLiteral("camToolStatus"));
  m_status->setWordWrap(true);
  m_status->setVisible(false);
  right->addWidget(m_status);
  auto* toolButtons = new QHBoxLayout;
  m_addTool = button("camAddTool", tr("Add Tool…"), tr("Adds a tool to the machine's library"), [this] { addTool(); });
  m_editTool = button("camEditTool", tr("Edit Tool…"), tr("Changes the selected tool"), [this] { editTool(); });
  m_deleteTool = button("camDeleteTool", tr("Delete Tool"), tr("Takes the selected tool out of the library"),
                        [this] { deleteTool(); });
  toolButtons->addWidget(m_addTool);
  toolButtons->addWidget(m_editTool);
  toolButtons->addWidget(m_deleteTool);
  // The rest of the tool commands (also the table's context menu).
  m_moreTools = new QPushButton(tr("Tools"));
  m_moreTools->setObjectName(QStringLiteral("camMoreTools"));
  m_moreTools->setToolTip(tr("Duplicate, copy, paste, copy or move to another machine, renumber"));
  m_moreTools->setAutoDefault(false);
  auto* moreMenu = new QMenu(m_moreTools);
  connect(moreMenu, &QMenu::aboutToShow, this, [this, moreMenu] { fillToolMenu(moreMenu, false); });
  m_moreTools->setMenu(moreMenu);
  toolButtons->addWidget(m_moreTools);
  toolButtons->addStretch(1);
  // Files: tools and machines written and read back, and the milling tools
  // of a tool library's JSON or .tools file.
  m_import = new QPushButton(tr("Import"));
  m_import->setObjectName(QStringLiteral("camImport"));
  m_import->setToolTip(tr("Reads tools or a machine from a file"));
  m_import->setAutoDefault(false);
  auto* importMenu = new QMenu(m_import);
  QAction* toolsFile = importMenu->addAction(tr("Tools from File…"));
  toolsFile->setObjectName(QStringLiteral("camImportToolsFile"));
  toolsFile->setToolTip(tr("Adds a file's tools to the machine: MitCad tools or machine files, tool libraries"));
  connect(toolsFile, &QAction::triggered, this, [this] { importTools(); });
  importMenu->addSeparator();
  QAction* machineFile = importMenu->addAction(tr("Machine from File…"));
  machineFile->setObjectName(QStringLiteral("camImportMachineFile"));
  connect(machineFile, &QAction::triggered, this, [this] { importMachineFile(); });
  connect(importMenu, &QMenu::aboutToShow, this,
          [this, toolsFile] { toolsFile->setEnabled(!machineJson(currentMachine()).isEmpty()); });
  m_import->setMenu(importMenu);
  toolButtons->addWidget(m_import);
  m_export = new QPushButton(tr("Export"));
  m_export->setObjectName(QStringLiteral("camExport"));
  m_export->setToolTip(tr("Writes the tools or the machine to a file: a backup, another computer, a spreadsheet"));
  m_export->setAutoDefault(false);
  auto* exportMenu = new QMenu(m_export);
  QAction* csv = exportMenu->addAction(QString());
  csv->setObjectName(QStringLiteral("camExportCsv"));
  connect(csv, &QAction::triggered, this, [this] { exportTools(true); });
  QAction* toolsOut = exportMenu->addAction(QString());
  toolsOut->setObjectName(QStringLiteral("camExportTools"));
  connect(toolsOut, &QAction::triggered, this, [this] { exportTools(false); });
  exportMenu->addSeparator();
  QAction* machineOut = exportMenu->addAction(tr("Machine to File…"));
  machineOut->setObjectName(QStringLiteral("camExportMachine"));
  machineOut->setToolTip(tr("The machine with its tools and zones, to read back with Import › Machine from File…"));
  connect(machineOut, &QAction::triggered, this, [this] { exportMachine(); });
  connect(exportMenu, &QMenu::aboutToShow, this, [this, csv, toolsOut] {
    const QList<int> chosen = selectedTools();
    const int n = static_cast<int>(selectedTools(true).size());
    // The entries' texts without a count: the same in every language's
    // plural rules (the count is under the table).
    csv->setText(chosen.isEmpty() ? tr("All Tools to Spreadsheet (CSV)…")
                                  : tr("Selected Tools to Spreadsheet (CSV)…"));
    toolsOut->setText(chosen.isEmpty() ? tr("All Tools to File…") : tr("Selected Tools to File…"));
    csv->setEnabled(n > 0);
    toolsOut->setEnabled(n > 0);
  });
  m_export->setMenu(exportMenu);
  toolButtons->addWidget(m_export);
  auto* close = new QDialogButtonBox(QDialogButtonBox::Close);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);
  toolButtons->addWidget(close);
  right->addLayout(toolButtons);
  split->addWidget(rightWidget);
  split->setStretchFactor(0, 1);
  split->setStretchFactor(1, 3);

  // Keys of the table (only there: Delete in the search field deletes text).
  const auto shortcut = [this](const QKeySequence& keys, auto slot) {
    auto* action = new QAction(this);
    action->setShortcut(keys);
    action->setShortcutContext(Qt::WidgetShortcut);
    m_tools->addAction(action);
    connect(action, &QAction::triggered, this, slot);
  };
  shortcut(QKeySequence::Delete, [this] { deleteTool(); });
  shortcut(QKeySequence::Copy, [this] { copyTools(); });
  shortcut(QKeySequence::Paste, [this] { pasteTools(); });
  shortcut(QKeySequence(Qt::CTRL | Qt::Key_D), [this] { duplicateTools(); });
  shortcut(QKeySequence(Qt::Key_F2), [this] { editTool(); });
  auto* find = new QAction(this);
  find->setShortcut(QKeySequence::Find);
  find->setShortcutContext(Qt::WindowShortcut);
  addAction(find);
  connect(find, &QAction::triggered, this, [this] {
    m_search->setFocus();
    m_search->selectAll();
  });

  connect(m_list, &QListWidget::currentRowChanged, this, [this] { showMachine(); });
  // Enter or a double click edits.
  connect(m_tools, &QTreeWidget::itemActivated, this, [this] { editTool(); });
  connect(m_tools, &QTreeWidget::itemSelectionChanged, this, [this] { updateToolButtons(); });
  connect(m_tools, &QWidget::customContextMenuRequested, this, [this](const QPoint& at) {
    if (machineJson(currentMachine()).isEmpty()) {
      return;
    }
    QMenu menu(this);
    fillToolMenu(&menu, true);
    execMenu(&menu, m_tools->viewport()->mapToGlobal(at));
  });
  connect(m_tools->header(), &QWidget::customContextMenuRequested, this,
          [this](const QPoint& at) { showHeaderMenu(at); });
  // A column the user widens or narrows keeps its width (no more fitting).
  connect(m_tools->header(), &QHeaderView::sectionResized, this, [this] {
    if (QApplication::mouseButtons() != Qt::NoButton) {
      m_tableRestored = true;
    }
  });
  connect(m_search, &QLineEdit::textChanged, this, [this] { filterTools(); });
  connect(m_shapeFilter, &QComboBox::currentIndexChanged, this, [this] { filterTools(); });
  resize(980, 520);
  const QSettings settings;
  restoreGeometry(settings.value(QStringLiteral("cam/machinesDialog/geometry")).toByteArray());
  split->restoreState(settings.value(QStringLiteral("cam/machinesDialog/split")).toByteArray());
  refresh();
}

CamMachinesDialog::~CamMachinesDialog() {
  saveTable();
  QSettings settings;
  settings.setValue(QStringLiteral("cam/machinesDialog/geometry"), saveGeometry());
  if (auto* split = findChild<QSplitter*>(QStringLiteral("camMachinesSplit"))) {
    settings.setValue(QStringLiteral("cam/machinesDialog/split"), split->saveState());
  }
}

void CamMachinesDialog::refresh() {
  const QString selected = currentMachine();
  m_listLabel->setText(!inLibrary() ? tr("Machines of this design")
                       : m_host.library == QStringLiteral("project") ? tr("Machines of this project's library")
                                                                     : tr("Machines of your library"));
  try {
    m_machines = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                     .toObject()
                     .value(QStringLiteral("machines"))
                     .toArray();
    m_dialects = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_dialects")}})
                     .toObject()
                     .value(QStringLiteral("dialects"))
                     .toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM machines not read: %1").arg(QString::fromUtf8(e.what()));
    m_machines = QJsonArray();
  }
  {
    const QSignalBlocker blocker(m_list);
    m_list->clear();
    for (const QJsonValue& value : std::as_const(m_machines)) {
      const QJsonObject machine = value.toObject();
      const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
      const int tools = static_cast<int>(
          machine.value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray().size());
      auto* item = new QListWidgetItem(QStringLiteral("%1 (%2)").arg(text(body, "name"), text(body, "controller")), m_list);
      item->setToolTip(tr("%n tool(s)", nullptr, tools));
      item->setData(Qt::UserRole, text(machine, "id"));
    }
  }
  QStringList logged;
  for (const QJsonValue& value : std::as_const(m_machines)) {
    const QJsonObject machine = value.toObject();
    logged << QStringLiteral("%1 %2 tool(s)")
                  .arg(text(machine, "id"))
                  .arg(machine.value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray().size());
  }
  // "CAM machine library user: …" in a library's window.
  const QString line = (inLibrary() ? QStringLiteral("CAM machine library %1: ").arg(m_host.library)
                                    : QStringLiteral("CAM machines dialog: ")) +
                       QStringLiteral("%1 machine(s)%2")
                           .arg(m_machines.size())
                           .arg(logged.isEmpty() ? QString() : QStringLiteral(": ") + logged.join(QStringLiteral(", ")));
  if (line != m_logged) {
    m_logged = line;
    qInfo().noquote() << line;
  }
  selectMachine(selected);
  if (m_list->currentRow() < 0 && m_list->count() > 0) {
    m_list->setCurrentRow(0);
  }
  showMachine();
}

void CamMachinesDialog::selectMachine(const QString& id) {
  for (int row = 0; row < m_list->count(); ++row) {
    if (m_list->item(row)->data(Qt::UserRole).toString() == id) {
      m_list->setCurrentRow(row);
      return;
    }
  }
}

QString CamMachinesDialog::currentMachine() const {
  const QListWidgetItem* item = m_list != nullptr ? m_list->currentItem() : nullptr;
  return item != nullptr ? item->data(Qt::UserRole).toString() : QString();
}

QJsonObject CamMachinesDialog::machineJson(const QString& id) const {
  for (const QJsonValue& value : m_machines) {
    if (text(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return {};
}

int CamMachinesDialog::currentTool() const {
  const QTreeWidgetItem* item = m_tools->currentItem();
  return item != nullptr ? item->data(0, Qt::UserRole).toInt() : 0;
}

void CamMachinesDialog::showMachine() {
  const QJsonObject machine = machineJson(currentMachine());
  const bool any = !machine.isEmpty();
  m_editMachine->setEnabled(any);
  m_deleteMachine->setEnabled(any);
  m_saveMachine->setEnabled(any);
  {
    // Ticked for the design's copy of the default machine: its origin is
    // that entry of your library (mitcad#2805); in your library's window
    // for that entry. The project's library has no default.
    const QJsonObject origin = machine.value(QStringLiteral("origin")).toObject();
    const QString wanted = defaultMachine();
    const QSignalBlocker blocker(m_default);
    m_default->setVisible(m_host.library != QStringLiteral("project"));
    m_default->setEnabled(any);
    m_default->setChecked(any && !wanted.isEmpty() &&
                          (inLibrary() ? currentMachine() == wanted
                                       : text(origin, "library") == QStringLiteral("user") &&
                                             text(origin, "id") == wanted));
  }
  m_addTool->setEnabled(any);
  if (inLibrary()) {
    m_duplicateMachine->setEnabled(any);
    m_addToDesign->setEnabled(any && m_design.design);
  }
  m_moreTools->setEnabled(any);
  m_export->setEnabled(any);
  // The tools selected stay selected when the same machine is shown again.
  const QString shownId = currentMachine();
  if (m_select.isEmpty() && shownId == m_shown) {
    m_select = selectedTools();
  } else if (shownId != m_shown) {
    m_select.clear();
  }
  m_shown = shownId;
  m_tools->clear();
  if (!any) {
    m_summary->setText(inLibrary() ? tr("No machine in this library yet: New Machine…, or Save to Library in a "
                                        "design's Machines and Tools…")
                                   : tr("No machine yet: New Machine… or Import from Library…"));
    m_shapeFilter->clear();
    m_count->clear();
    updateToolButtons();
    return;
  }
  const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  if (!qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")) {
    const QJsonDocument zones(body.value(QStringLiteral("zones")).toArray());
    qInfo().noquote() << QStringLiteral("CAM machine zones: %1: %2")
                             .arg(text(machine, "id"), QString::fromUtf8(zones.toJson(QJsonDocument::Compact)));
    // A mill-turn's codes and sub-spindle (mitcad#2375), the turret's body
    // (mitcad#2405) and those of single stations (mitcad#2412).
    const QJsonObject latheJson = body.value(QStringLiteral("lathe")).toObject();
    if (latheJson.contains(QStringLiteral("mill_turn")) || latheJson.contains(QStringLiteral("sub_spindle"))) {
      const QJsonDocument codes(QJsonObject{{QStringLiteral("mill_turn"), latheJson.value(QStringLiteral("mill_turn"))},
                                            {QStringLiteral("sub_spindle"), latheJson.value(QStringLiteral("sub_spindle"))},
                                            {QStringLiteral("turret_body"), latheJson.value(QStringLiteral("turret_body"))},
                                            {QStringLiteral("station_bodies"),
                                             latheJson.value(QStringLiteral("station_bodies"))}});
      qInfo().noquote() << QStringLiteral("CAM machine mill-turn codes: %1: %2")
                               .arg(text(machine, "id"), QString::fromUtf8(codes.toJson(QJsonDocument::Compact)));
    }
    // The tool change position by the controller's G30 (mitcad#2765).
    if (latheJson.value(QStringLiteral("change_g30")).toBool()) {
      qInfo().noquote() << QStringLiteral("CAM machine tool change by G30: %1").arg(text(machine, "id"));
    }
  }
  const QJsonObject travel = body.value(QStringLiteral("travel")).toObject();
  const QJsonArray min = travel.value(QStringLiteral("min")).toArray();
  const QJsonArray max = travel.value(QStringLiteral("max")).toArray();
  const QJsonObject spindle = body.value(QStringLiteral("spindle")).toObject();
  const int users = static_cast<int>(machine.value(QStringLiteral("used_by")).toArray().size());
  QString controller = text(body, "controller");
  for (const QJsonValue& dialect : std::as_const(m_dialects)) {
    if (text(dialect.toObject(), "id") == controller) {
      controller = text(dialect.toObject(), "label");
    }
  }
  const bool lathe = isLathe(body);
  if (lathe) {
    // A lathe's travel in its axes: X a radius from the spindle axis, Z
    // along it (mitcad#2230).
    const QJsonObject latheJson = body.value(QStringLiteral("lathe")).toObject();
    // In a library no setup uses it: its version instead.
    m_summary->setText((inLibrary() ? tr("%1, a lathe, controller %2. Travel X %3 (a radius), Z %4; spindle %5 to %6 "
                                         "rpm; turret of %7 stations; chuck %8 across, %9 long. Version %n in the "
                                         "library.",
                                         nullptr, machine.value(QStringLiteral("version")).toInt())
                                    : tr("%1, a lathe, controller %2. Travel X %3 (a radius), Z %4; spindle %5 to %6 "
                                         "rpm; turret of %7 stations; chuck %8 across, %9 long. Used by %n setup(s).",
                                         nullptr, users))
                           .arg(text(body, "name"), controller,
                                m_host.lengthText(max.at(0).toDouble() - min.at(0).toDouble()),
                                m_host.lengthText(max.at(2).toDouble() - min.at(2).toDouble()),
                                plain(numberOf(spindle, "min_rpm")), plain(numberOf(spindle, "max_rpm")),
                                QString::number(latheJson.value(QStringLiteral("turret_stations")).toInt(12)),
                                m_host.lengthText(numberOf(latheJson, "chuck_diameter")),
                                m_host.lengthText(numberOf(latheJson, "chuck_length"))));
    setTableKind(QStringLiteral("lathe"), {tr("Station"), tr("Name"), tr("Kind"), tr("Nose Radius"), tr("Width"),
                                           tr("Thread Angle"), tr("Holder Size"), tr("Depth of Cut"), tr("Overhang")});
    qInfo().noquote() << QStringLiteral("CAM lathe shown: %1: %2, turret %3 stations, chuck %4 x %5 mm")
                             .arg(text(machine, "id"), text(body, "controller"))
                             .arg(latheJson.value(QStringLiteral("turret_stations")).toInt(12))
                             .arg(plain(numberOf(latheJson, "chuck_diameter")),
                                  plain(numberOf(latheJson, "chuck_length")));
  } else {
    m_summary->setText((inLibrary() ? tr("%1, controller %2. Travel %3 × %4 × %5; spindle %6 to %7 rpm. Version %n "
                                         "in the library.",
                                         nullptr, machine.value(QStringLiteral("version")).toInt())
                                    : tr("%1, controller %2. Travel %3 × %4 × %5; spindle %6 to %7 rpm. Used by %n "
                                         "setup(s).",
                                         nullptr, users))
                           .arg(text(body, "name"), controller,
                                m_host.lengthText(max.at(0).toDouble() - min.at(0).toDouble()),
                                m_host.lengthText(max.at(1).toDouble() - min.at(1).toDouble()),
                                m_host.lengthText(max.at(2).toDouble() - min.at(2).toDouble()),
                                plain(numberOf(spindle, "min_rpm")), plain(numberOf(spindle, "max_rpm"))));
    setTableKind(QStringLiteral("mill"), {tr("Number"), tr("Name"), tr("Shape"), tr("Diameter"), tr("Shank"),
                                          tr("Flute Length"), tr("Stick-Out"), tr("Holder"), tr("Speeds and Feeds")});
  }
  // Rows sorted while filled: sorting is turned on again after.
  m_tools->setSortingEnabled(false);
  QStringList shapesShown;
  QStringList logged;
  for (const QJsonValue& value : machine.value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray()) {
    const QJsonObject tool = value.toObject();
    const int number = tool.value(QStringLiteral("number")).toInt();
    if (lathe) {
      const QJsonObject shape = tool.value(QStringLiteral("shape")).toObject();
      const QString kind = text(shape, "kind");
      // A live tool (mitcad#2067) by its holder: the face or the diameter.
      const bool liveTool = shapeKinds().contains(kind);
      // In the B head (mitcad#2319).
      const QString mount = text(tool, "mount");
      const QString kindShown = liveTool ? (mount == QStringLiteral("radial")
                                                ? tr("%1, live on the diameter").arg(shapeName(kind))
                                            : mount == QStringLiteral("head")
                                                ? tr("%1, in the B head").arg(shapeName(kind))
                                                : tr("%1, live on the face").arg(shapeName(kind)))
                                : shape.value(QStringLiteral("inside")).toBool()
                                    ? tr("%1, in a bore").arg(shapeName(kind))
                                    : shapeName(kind);
      const auto shapeLength = [this, &shape](const char* key) {
        return shape.contains(QLatin1String(key)) ? m_host.lengthText(numberOf(shape, key)) : QString();
      };
      const QString angle = kind == QStringLiteral("threading")
                                ? plain(numberOf(shape, "angle", 60.0)) + QStringLiteral("°")
                                : QString();
      auto* row = new ToolRow(
          m_tools, {QString::number(number), text(tool, "name"), kindShown, shapeLength("nose_radius"),
                    shapeLength("width"), angle, m_host.lengthText(numberOf(tool, "diameter")),
                    m_host.lengthText(numberOf(tool, "flute_length")), m_host.lengthText(numberOf(tool, "length"))});
      row->setData(0, Qt::UserRole, number);
      row->setData(0, kShapeRole, kind);
      row->setData(0, kSortRole, number);
      row->setToolTip(1, text(tool, "name"));
      if (shape.contains(QStringLiteral("nose_radius"))) row->setData(3, kSortRole, numberOf(shape, "nose_radius"));
      if (shape.contains(QStringLiteral("width"))) row->setData(4, kSortRole, numberOf(shape, "width"));
      if (!angle.isEmpty()) row->setData(5, kSortRole, numberOf(shape, "angle", 60.0));
      row->setData(6, kSortRole, numberOf(tool, "diameter"));
      row->setData(7, kSortRole, numberOf(tool, "flute_length"));
      row->setData(8, kSortRole, numberOf(tool, "length"));
      if (!shapesShown.contains(kind)) shapesShown << kind;
      logged << QStringLiteral("T%1 %2").arg(number).arg(text(tool, "name"));
      continue;
    }
    const QJsonObject cutting = tool.value(QStringLiteral("cutting")).toObject();
    const QString shank = tool.contains(QStringLiteral("shank_diameter"))
                              ? m_host.lengthText(tool.value(QStringLiteral("shank_diameter")).toDouble())
                              : QString();
    const QString feeds = cutting.isEmpty()
                              ? QString()
                              : tr("%1 rpm, %2/min, plunge %3/min")
                                    .arg(plain(numberOf(cutting, "spindle_rpm")),
                                         m_host.lengthText(numberOf(cutting, "feed")),
                                         m_host.lengthText(numberOf(cutting, "plunge_feed")));
    const QString kind = text(tool.value(QStringLiteral("shape")).toObject(), "kind");
    auto* row = new ToolRow(
        m_tools, {QString::number(number), text(tool, "name"), shapeName(kind),
                  m_host.lengthText(numberOf(tool, "diameter")), shank, m_host.lengthText(numberOf(tool, "flute_length")),
                  m_host.lengthText(numberOf(tool, "length")), text(tool, "holder"), feeds});
    row->setData(0, Qt::UserRole, number);
    row->setData(0, kShapeRole, kind);
    row->setData(0, kSortRole, number);
    row->setToolTip(1, text(tool, "name")); // a long name is cut short
    row->setData(3, kSortRole, numberOf(tool, "diameter"));
    if (!shank.isEmpty()) row->setData(4, kSortRole, numberOf(tool, "shank_diameter"));
    row->setData(5, kSortRole, numberOf(tool, "flute_length"));
    row->setData(6, kSortRole, numberOf(tool, "length"));
    if (!cutting.isEmpty()) row->setData(8, kSortRole, numberOf(cutting, "spindle_rpm"));
    if (!shapesShown.contains(kind)) shapesShown << kind;
    logged << QStringLiteral("T%1 %2").arg(number).arg(text(tool, "name"));
  }
  m_tools->setSortingEnabled(true);
  // Columns fitted to the tools until the user's own widths are restored;
  // a long name does not push the other columns out of sight.
  if (!m_tableRestored) {
    for (int column = 0; column < m_tools->columnCount() - 1; ++column) {
      m_tools->resizeColumnToContents(column);
    }
    m_tools->setColumnWidth(1, std::min(m_tools->columnWidth(1), 300));
  }
  // The shape filter: the shapes this machine's tools have.
  {
    const QString filtered = m_shapeFilter->currentData().toString();
    const QSignalBlocker blocker(m_shapeFilter);
    m_shapeFilter->clear();
    m_shapeFilter->addItem(lathe ? tr("All kinds") : tr("All shapes"), QString());
    for (const QString& kind : lathe ? latheKinds() + shapeKinds() : shapeKinds()) {
      if (shapesShown.contains(kind)) {
        m_shapeFilter->addItem(shapeName(kind), kind);
      }
    }
    m_shapeFilter->setCurrentIndex(std::max(0, m_shapeFilter->findData(filtered)));
  }
  // The tools to select (kept, pasted, duplicated, renumbered…).
  {
    const QSignalBlocker blocker(m_tools);
    QTreeWidgetItem* first = nullptr;
    for (int i = 0; i < m_tools->topLevelItemCount(); ++i) {
      QTreeWidgetItem* row = m_tools->topLevelItem(i);
      if (m_select.contains(row->data(0, Qt::UserRole).toInt())) {
        row->setSelected(true);
        if (first == nullptr) first = row;
      }
    }
    if (first != nullptr) {
      m_tools->setCurrentItem(first, 0, QItemSelectionModel::NoUpdate);
      m_tools->scrollToItem(first);
    }
  }
  m_select.clear();
  filterTools();
  qInfo().noquote() << QStringLiteral("CAM machine shown: %1: %2")
                           .arg(text(machine, "id"), logged.isEmpty() ? QStringLiteral("no tools")
                                                                      : logged.join(QStringLiteral(" | ")));
  // For the UI tests: the tools the operations on it cut with (mitcad#2839).
  if (!qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") && !inLibrary()) {
    QStringList operations;
    try {
      const QJsonObject uses = m_host
                                   .query({{QStringLiteral("query"), QStringLiteral("cam_tool_uses")},
                                           {QStringLiteral("machine"), text(machine, "id")}})
                                   .toObject();
      for (const QJsonValue& value : uses.value(QStringLiteral("uses")).toArray()) {
        const QJsonObject use = value.toObject();
        operations << QStringLiteral("%1 T%2%3")
                          .arg(text(use, "name"))
                          .arg(use.value(QStringLiteral("tool")).toInt())
                          .arg(use.value(QStringLiteral("has_tool")).toBool() ? QString() : QStringLiteral(" (no tool)"));
      }
    } catch (const std::exception& e) {
      operations << QString::fromUtf8(e.what());
    }
    qInfo().noquote() << QStringLiteral("CAM machine operations: %1: %2")
                             .arg(text(machine, "id"), operations.isEmpty() ? QStringLiteral("none")
                                                                            : operations.join(QStringLiteral(", ")));
  }
}

bool CamMachinesDialog::run(const QJsonObject& command, const QString& what, const QString& action, QJsonObject* result) {
  if (m_host.run(command, result)) {
    refresh();
    return true;
  }
  const QString reason = modelMessage(userText(m_host.lastError()));
  qInfo().noquote() << QStringLiteral("CAM machines: %1 refused: %2").arg(action, m_host.lastError());
  sheetWarning(this, windowTitle(), QStringLiteral("%1:\n%2").arg(what, reason));
  refresh();
  return false;
}

bool CamMachinesDialog::evaluate(const QString& typed, const QString& kind, double* value) const {
  try {
    const QJsonObject answer = m_host
                                   .query({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                           {QStringLiteral("expression"), typed.trimmed()},
                                           {QStringLiteral("kind"), kind}})
                                   .toObject();
    if (!answer.value(QStringLiteral("value")).isDouble()) {
      return false;
    }
    *value = answer.value(QStringLiteral("value")).toDouble();
    return true;
  } catch (const std::exception&) {
    return false;
  }
}

std::optional<QJsonObject> CamMachinesDialog::askZone(QDialog* parent, QJsonObject zone, bool lathe, bool sub,
                                                      bool latheY) {
  const QJsonObject bounds = zone.value(QStringLiteral("bounds")).toObject();
  QJsonArray minimum = bounds.value(QStringLiteral("min")).toArray();
  QJsonArray maximum = bounds.value(QStringLiteral("max")).toArray();
  const bool adding = zone.isEmpty();
  if (adding) {
    minimum = QJsonArray{0, 0, 0};
    maximum = QJsonArray{0, 0, 0};
  }

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camMachineZoneDialog"));
  dialog.setWindowTitle(adding ? tr("Add Zone") : tr("Edit Zone"));
  auto* form = new QFormLayout;
  QLineEdit* name = field(QStringLiteral("camMachineZoneName"), text(zone, "name"));
  form->addRow(tr("Name"), name);
  struct AxisFields {
    QLineEdit* minimum = nullptr;
    QLineEdit* maximum = nullptr;
  };
  std::array<AxisFields, 3> fields{};
  const auto shown = [adding](double value) {
    return adding ? QString() : QString::number(value, 'g', QLocale::FloatingPointShortest) + QStringLiteral(" mm");
  };
  // A lathe's Y on a lathe with a Y axis (mitcad#2412); equal bounds (as
  // a lathe's zones had before) are shown empty: not limited in Y.
  const bool yUnlimited = lathe && maximum.at(1).toDouble() <= minimum.at(1).toDouble();
  for (int axis = 0; axis < 3; ++axis) {
    if (lathe && !latheY && axis == 1) {
      continue;
    }
    const QString label = zoneAxis(axis, lathe);
    const QLatin1Char key("XYZ"[axis]);
    // A zone moving with the sub-spindle (mitcad#2392): its Z from the
    // sub-spindle's jaws' face.
    const QString tip = !lathe      ? QString()
                        : axis == 0 ? tr("Measure X as a radius from the spindle axis.")
                        : axis == 1 ? tr("Measure Y along the Y axis; leave both empty for a zone not limited in Y.")
                        : sub       ? tr("Measure Z from the sub-spindle's jaws' face, positive away from the main "
                                         "spindle.")
                                    : tr("Measure Z along the spindle axis.");
    if (lathe && axis == 1 && yUnlimited) {
      fields[axis].minimum = field(QStringLiteral("camMachineZoneMinY"), QString(), tip);
      fields[axis].maximum = field(QStringLiteral("camMachineZoneMaxY"), QString(), tip);
      form->addRow(tr("Minimum %1").arg(label), fields[axis].minimum);
      form->addRow(tr("Maximum %1").arg(label), fields[axis].maximum);
      continue;
    }
    fields[axis].minimum = field(QStringLiteral("camMachineZoneMin") + key, shown(minimum.at(axis).toDouble()), tip);
    fields[axis].maximum = field(QStringLiteral("camMachineZoneMax") + key, shown(maximum.at(axis).toDouble()), tip);
    form->addRow(tr("Minimum %1").arg(label), fields[axis].minimum);
    form->addRow(tr("Maximum %1").arg(label), fields[axis].maximum);
  }
  auto* message = new QLabel;
  message->setObjectName(QStringLiteral("camMachineZoneMessage"));
  message->setWordWrap(true);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  auto* layout = new QVBoxLayout(&dialog);
  layout->addLayout(form);
  layout->addWidget(message);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
    const auto refuse = [message](QLineEdit* edit, const QString& reason) {
      message->setText(reason);
      edit->setFocus();
      edit->selectAll();
    };
    const QString title = name->text().trimmed();
    if (title.isEmpty()) {
      refuse(name, tr("Enter a name for the zone."));
      return;
    }
    // A lathe without a Y axis checks X and Z: an existing zone keeps its Y
    // bounds (from a file or a library); with a Y axis Y is asked too.
    QJsonArray lo = minimum;
    QJsonArray hi = maximum;
    for (int axis = 0; axis < 3; ++axis) {
      const AxisFields& range = fields[axis];
      if (range.minimum == nullptr) {
        continue;
      }
      const QString label = zoneAxis(axis, lathe);
      double lower = 0.0;
      double upper = 0.0;
      // A lathe's zone not limited in Y: both ends empty, kept as equal
      // bounds (mitcad#2412).
      if (lathe && axis == 1 && range.minimum->text().trimmed().isEmpty() &&
          range.maximum->text().trimmed().isEmpty()) {
        lo.replace(axis, 0.0);
        hi.replace(axis, 0.0);
        continue;
      }
      if (!evaluate(range.minimum->text(), QStringLiteral("length"), &lower) || !std::isfinite(lower)) {
        refuse(range.minimum, tr("Enter a length for Minimum %1.").arg(label));
        return;
      }
      if (!evaluate(range.maximum->text(), QStringLiteral("length"), &upper) || !std::isfinite(upper)) {
        refuse(range.maximum, tr("Enter a length for Maximum %1.").arg(label));
        return;
      }
      if (lower > upper) {
        refuse(range.maximum, tr("Minimum %1 must be at or below Maximum %1.").arg(label));
        return;
      }
      lo.replace(axis, lower);
      hi.replace(axis, upper);
    }
    zone.insert(QStringLiteral("name"), title);
    zone.insert(QStringLiteral("bounds"), QJsonObject{{QStringLiteral("min"), lo}, {QStringLiteral("max"), hi}});
    dialog.accept();
  });
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }
  return zone;
}

QWidget* CamMachinesDialog::machineZonesPage(QDialog* dialog, QJsonArray& zones, bool lathe, bool sub,
                                              std::function<bool()> latheY) {
  auto* page = new QWidget;
  auto* layout = new QVBoxLayout(page);
  // The zones moving with the sub-spindle (mitcad#2392): their own list and
  // buttons, Z from its jaws' face.
  auto* guidance = new QLabel(sub ? tr("Enter X in machine coordinates and Z from the sub-spindle's jaws' face, "
                                       "positive away from the main spindle. These zones move with the sub-spindle.")
                                  : tr("Enter the bounds in machine coordinates."));
  guidance->setWordWrap(true);
  layout->addWidget(guidance);
  const QString prefix = sub ? QStringLiteral("camMachineSubZone") : QStringLiteral("camMachineZone");
  auto* list = new QTreeWidget;
  list->setObjectName(prefix + QStringLiteral("List"));
  list->setRootIsDecorated(false);
  panel::setCompactIndentation(list, panel::Indent::Flat);
  // Y on a mill, and on a lathe with a Y axis as the list is shown
  // (mitcad#2412).
  const auto withY = [lathe, latheY] { return !lathe || (latheY && latheY()); };
  list->header()->setSectionResizeMode(QHeaderView::ResizeToContents);
  layout->addWidget(list, 1);

  auto* actions = new QHBoxLayout;
  auto* add = new QPushButton(tr("Add Zone…"));
  auto* edit = new QPushButton(tr("Edit Zone…"));
  auto* remove = new QPushButton(tr("Remove Zone"));
  add->setObjectName(prefix + QStringLiteral("Add"));
  edit->setObjectName(prefix + QStringLiteral("Edit"));
  remove->setObjectName(prefix + QStringLiteral("Remove"));
  for (QPushButton* button : {add, edit, remove}) {
    button->setAutoDefault(false);
    actions->addWidget(button);
  }
  actions->addStretch(1);
  layout->addLayout(actions);

  const auto showZones = [this, list, &zones, lathe, withY](int selected) {
    list->clear();
    const bool y = withY();
    QStringList headers{tr("Name"), zoneAxis(0, lathe)};
    if (y) {
      headers << zoneAxis(1, lathe);
    }
    headers << zoneAxis(2, lathe);
    list->setColumnCount(static_cast<int>(headers.size()));
    list->setHeaderLabels(headers);
    for (const QJsonValue& value : std::as_const(zones)) {
      const QJsonObject zone = value.toObject();
      const QJsonObject bounds = zone.value(QStringLiteral("bounds")).toObject();
      const QJsonArray lo = bounds.value(QStringLiteral("min")).toArray();
      const QJsonArray hi = bounds.value(QStringLiteral("max")).toArray();
      const QString name = text(zone, "name");
      QStringList cells{name.isEmpty() ? tr("Unnamed zone") : name};
      for (int axis = 0; axis < 3; ++axis) {
        if (axis == 1 && !y) {
          continue;
        }
        // A lathe's zone with equal Y bounds is not limited in Y.
        if (axis == 1 && lathe && hi.at(1).toDouble() <= lo.at(1).toDouble()) {
          cells << tr("Not limited");
          continue;
        }
        cells << tr("%1 to %2").arg(m_host.lengthText(lo.at(axis).toDouble()),
                                   m_host.lengthText(hi.at(axis).toDouble()));
      }
      new QTreeWidgetItem(list, cells);
    }
    if (selected >= 0 && selected < list->topLevelItemCount()) {
      list->setCurrentItem(list->topLevelItem(selected));
    }
  };
  const auto enableActions = [list, edit, remove] {
    const bool selected = list->currentItem() != nullptr;
    edit->setEnabled(selected);
    remove->setEnabled(selected);
  };
  connect(list, &QTreeWidget::currentItemChanged, page, enableActions);
  connect(add, &QPushButton::clicked, page, [this, dialog, &zones, lathe, sub, showZones, withY] {
    if (const auto zone = askZone(dialog, {}, lathe, sub, lathe && withY())) {
      zones.append(*zone);
      showZones(static_cast<int>(zones.size()) - 1);
    }
  });
  const auto editZone = [this, dialog, list, &zones, lathe, sub, showZones, withY] {
    const int row = list->indexOfTopLevelItem(list->currentItem());
    if (row >= 0) {
      if (const auto zone = askZone(dialog, zones.at(row).toObject(), lathe, sub, lathe && withY())) {
        zones.replace(row, *zone);
        showZones(row);
      }
    }
  };
  connect(edit, &QPushButton::clicked, page, editZone);
  connect(list, &QTreeWidget::itemDoubleClicked, page, editZone);
  connect(remove, &QPushButton::clicked, page, [list, &zones, showZones] {
    const int row = list->indexOfTopLevelItem(list->currentItem());
    if (row >= 0) {
      zones.removeAt(row);
      showZones(std::min(row, static_cast<int>(zones.size()) - 1));
    }
  });
  showZones(0);
  enableActions();
  return page;
}

void CamMachinesDialog::newMachine() {
  // The kind first (mitcad#2230): a milling machine, as before, or a lathe.
  QDialog ask(this);
  ask.setObjectName(QStringLiteral("camNewMachineDialog"));
  ask.setWindowTitle(tr("New Machine"));
  auto* askForm = new QFormLayout;
  auto* kind = new QComboBox;
  kind->setObjectName(QStringLiteral("camNewMachineKind"));
  kind->addItem(tr("Milling machine"), QStringLiteral("mill"));
  kind->addItem(tr("Lathe"), QStringLiteral("lathe"));
  kind->setToolTip(tr("A router or mill for the milling operations, or a lathe for turning"));
  askForm->addRow(tr("Kind"), kind);
  auto* askButtons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  auto* askLayout = new QVBoxLayout(&ask);
  askLayout->addLayout(askForm);
  askLayout->addWidget(askButtons);
  connect(askButtons, &QDialogButtonBox::accepted, &ask, &QDialog::accept);
  connect(askButtons, &QDialogButtonBox::rejected, &ask, &QDialog::reject);
  prepareModal(&ask);
  if (execDialog(&ask) != QDialog::Accepted) {
    return;
  }
  const bool lathe = kind->currentData().toString() == QStringLiteral("lathe");
  qInfo().noquote() << QStringLiteral("CAM new machine: %1").arg(lathe ? QStringLiteral("lathe") : QStringLiteral("mill"));
  // The first controller of that kind (`cam_dialects`' `lathe`).
  QString controller = lathe ? QStringLiteral("fanuc_turning") : QStringLiteral("grbl");
  for (const QJsonValue& value : std::as_const(m_dialects)) {
    if (value.toObject().value(QStringLiteral("lathe")).toBool() == lathe) {
      controller = text(value.toObject(), "id");
      break;
    }
  }
  // A router-sized machine, or a two-axis lathe with a 12-station turret
  // and a 160 mm chuck (its travel in the lathe's axes: X a radius from
  // the spindle axis, Z along it); the form below changes it.
  const QJsonObject machine =
      lathe ? QJsonObject{{QStringLiteral("name"), tr("Lathe")},
                          {QStringLiteral("controller"), controller},
                          {QStringLiteral("travel"), QJsonObject{{QStringLiteral("min"), QJsonArray{-5, 0, -300}},
                                                                 {QStringLiteral("max"), QJsonArray{150, 0, 200}}}},
                          {QStringLiteral("spindle"), QJsonObject{{QStringLiteral("min_rpm"), 50},
                                                                  {QStringLiteral("max_rpm"), 3000},
                                                                  {QStringLiteral("spin_up_seconds"), 2},
                                                                  {QStringLiteral("nose_diameter"), 0},
                                                                  {QStringLiteral("nose_length"), 0}}},
                          {QStringLiteral("max_feed"), 5000},
                          {QStringLiteral("rapid_feed"), 20000},
                          {QStringLiteral("lathe"), QJsonObject{{QStringLiteral("turret_stations"), 12},
                                                                {QStringLiteral("chuck_diameter"), 160},
                                                                {QStringLiteral("chuck_length"), 50}}}}
            : QJsonObject{
                  {QStringLiteral("name"), tr("Router")},
                  {QStringLiteral("controller"), controller},
                  {QStringLiteral("travel"), QJsonObject{{QStringLiteral("min"), QJsonArray{0, 0, -100}},
                                                         {QStringLiteral("max"), QJsonArray{600, 400, 0}}}},
                  {QStringLiteral("spindle"), QJsonObject{{QStringLiteral("min_rpm"), 8000},
                                                          {QStringLiteral("max_rpm"), 24000},
                                                          {QStringLiteral("spin_up_seconds"), 2},
                                                          {QStringLiteral("nose_diameter"), 50},
                                                          {QStringLiteral("nose_length"), 80}}},
                  {QStringLiteral("max_feed"), 5000},
                  {QStringLiteral("rapid_feed"), 5000},
                  {QStringLiteral("tool_changer"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("manual")}}}};
  // A free id: router, router-2, … (lathe, lathe-2, …)
  const QString base = lathe ? QStringLiteral("lathe") : QStringLiteral("router");
  QString id = base;
  for (int n = 2; !machineJson(id).isEmpty(); ++n) {
    id = QStringLiteral("%1-%2").arg(base).arg(n);
  }
  const QJsonObject start{{QStringLiteral("id"), id}, {QStringLiteral("machine"), machine}};
  // Added with these defaults, then Edit Machine…'s form for its own
  // values (Cancel there keeps the defaults; Delete Machine takes it out).
  QJsonObject result;
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")}, {QStringLiteral("machine"), start}};
  if (run(command, tr("Could not add the machine"), QStringLiteral("new machine"), &result)) {
    qInfo().noquote() << QStringLiteral("CAM machine set: %1 (new)").arg(id);
    selectMachine(id);
    editMachine();
  }
}

void CamMachinesDialog::editMachine() {
  const QJsonObject machine = machineJson(currentMachine());
  if (machine.isEmpty()) {
    return;
  }
  QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  const QJsonObject travel = body.value(QStringLiteral("travel")).toObject();
  const QJsonArray min = travel.value(QStringLiteral("min")).toArray();
  const QJsonArray max = travel.value(QStringLiteral("max")).toArray();
  QJsonObject spindle = body.value(QStringLiteral("spindle")).toObject();
  QJsonArray zones = body.value(QStringLiteral("zones")).toArray();

  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("camMachineDialog"));
  dialog.setWindowTitle(tr("Edit Machine"));
  auto* machinePage = new QWidget;
  auto* form = new QFormLayout(machinePage);
  QLineEdit* name = field(QStringLiteral("camMachineName"), text(body, "name"));
  form->addRow(tr("Name"), name);
  auto* controller = new QComboBox;
  controller->setObjectName(QStringLiteral("camMachineController"));
  // Only the dialects of the machine's kind (mitcad#2119): a lathe's
  // controller writes turning, a mill's milling; the model refuses the
  // other kind.
  const bool lathe = body.value(QStringLiteral("lathe")).isObject();
  for (const QJsonValue& value : std::as_const(m_dialects)) {
    const QJsonObject dialect = value.toObject();
    if (dialect.value(QStringLiteral("lathe")).toBool() != lathe) {
      continue;
    }
    // The design's posts of your own (mitcad#2838), named as such.
    const QString label = dialect.value(QStringLiteral("my_post")).toBool()
                              ? tr("%1 (My Post)").arg(text(dialect, "label"))
                              : text(dialect, "label");
    controller->addItem(label, text(dialect, "id"));
  }
  QStringList controllers;
  for (int i = 0; i < controller->count(); ++i) {
    controllers << controller->itemData(i).toString();
  }
  qInfo().noquote() << QStringLiteral("CAM machine controllers: %1: %2")
                           .arg(text(machine, "id"), controllers.join(QStringLiteral(", ")));
  // A stored controller that is not among them (a post of your own the
  // design does not keep, another build's dialect) stays chosen as it is,
  // never the first in its place (mitcad#2838).
  const QString stored = text(body, "controller");
  int chosen = controller->findData(stored);
  if (chosen < 0 && !stored.isEmpty()) {
    controller->addItem(tr("%1 (not available)").arg(stored), stored);
    chosen = controller->count() - 1;
  }
  controller->setCurrentIndex(std::max(0, chosen));
  controller->setToolTip(tr("The controller the machine runs: the G-code it is written for"));
  // Save as My Post beside it (mitcad#2880), as in Post Process: the chosen
  // controller's post copied, edited and kept in the design (and in this
  // window's library, else your library), then chosen as the controller;
  // the machine takes it with OK.
  auto* saveAsMine = new QPushButton(tr("Save as My Post…"));
  saveAsMine->setObjectName(QStringLiteral("camMachineSaveAsMyPost"));
  saveAsMine->setToolTip(tr("Copies the controller's post into a post of your own that updates never change"));
  connect(saveAsMine, &QPushButton::clicked, &dialog, [this, &dialog, controller, lathe] {
    Host host = m_design;
    host.library = m_host.library;
    const QString kept = saveAsMyPost(&dialog, host, controller->currentData().toString(), controller->currentText());
    if (kept.isEmpty()) {
      return;
    }
    try {
      m_dialects = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_dialects")}})
                       .toObject()
                       .value(QStringLiteral("dialects"))
                       .toArray();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM dialects not read: %1").arg(QString::fromUtf8(e.what()));
    }
    // The post as the list names it, chosen; a post kept again keeps its
    // row with its new name.
    QString label = kept;
    for (const QJsonValue& value : std::as_const(m_dialects)) {
      const QJsonObject dialect = value.toObject();
      if (text(dialect, "id") == kept && dialect.value(QStringLiteral("lathe")).toBool() == lathe) {
        label = tr("%1 (My Post)").arg(text(dialect, "label"));
      }
    }
    int index = controller->findData(kept);
    if (index < 0) {
      controller->addItem(label, kept);
      index = controller->count() - 1;
    } else {
      controller->setItemText(index, label);
    }
    controller->setCurrentIndex(index);
    qInfo().noquote() << QStringLiteral("CAM machine controller: %1, a post of your own").arg(kept);
  });
  auto* controllerRow = new QHBoxLayout;
  controllerRow->setContentsMargins(0, 0, 0, 0);
  controllerRow->addWidget(controller, 1);
  controllerRow->addWidget(saveAsMine);
  form->addRow(tr("Controller"), controllerRow);
  const auto mm = [](double value) { return plain(value) + QStringLiteral(" mm"); };
  // A lathe's travel is in its axes (mitcad#2230): X the tool's distance
  // from the spindle axis, Z along the spindle; it has no Y.
  QLineEdit* travelX =
      field(QStringLiteral("camMachineTravelX"), mm(max.at(0).toDouble() - min.at(0).toDouble()),
            lathe ? tr("How far the tool moves away from the spindle axis: a radius") : QString());
  QLineEdit* travelY = field(QStringLiteral("camMachineTravelY"), mm(max.at(1).toDouble() - min.at(1).toDouble()));
  QLineEdit* travelZ = field(QStringLiteral("camMachineTravelZ"), mm(max.at(2).toDouble() - min.at(2).toDouble()),
                             lathe ? tr("How far the tool moves along the spindle axis") : QString());
  form->addRow(tr("Travel X"), travelX);
  form->addRow(tr("Travel Y"), travelY);
  form->addRow(tr("Travel Z"), travelZ);
  form->setRowVisible(travelY, !lathe);
  QLineEdit* minRpm = field(QStringLiteral("camMachineMinRpm"), plain(numberOf(spindle, "min_rpm")));
  QLineEdit* maxRpm = field(QStringLiteral("camMachineMaxRpm"), plain(numberOf(spindle, "max_rpm")));
  QLineEdit* spinUp = field(QStringLiteral("camMachineSpinUp"), plain(numberOf(spindle, "spin_up_seconds")),
                            tr("Seconds the spindle needs to reach its speed"));
  form->addRow(tr("Lowest Spindle Speed (rpm)"), minRpm);
  form->addRow(tr("Highest Spindle Speed (rpm)"), maxRpm);
  form->addRow(tr("Spin-Up Time (s)"), spinUp);
  QLineEdit* noseDiameter = field(QStringLiteral("camMachineNoseDiameter"), mm(numberOf(spindle, "nose_diameter")),
                                  tr("The collet nut, holder and spindle body above the tool, as one cylinder"));
  QLineEdit* noseLength = field(QStringLiteral("camMachineNoseLength"), mm(numberOf(spindle, "nose_length")));
  form->addRow(tr("Spindle Nose Diameter"), noseDiameter);
  form->addRow(tr("Spindle Nose Length"), noseLength);
  form->setRowVisible(noseDiameter, !lathe);
  form->setRowVisible(noseLength, !lathe);
  QLineEdit* maxFeed = field(QStringLiteral("camMachineMaxFeed"), mm(numberOf(body, "max_feed")),
                             tr("The fastest cutting feed, a length per minute"));
  QLineEdit* rapid = field(QStringLiteral("camMachineRapid"), mm(numberOf(body, "rapid_feed")),
                           tr("The rapid rate, a length per minute, for the time estimates"));
  form->addRow(tr("Fastest Feed per Minute"), maxFeed);
  form->addRow(tr("Rapid Rate per Minute"), rapid);
  auto* changer = new QComboBox;
  changer->setObjectName(QStringLiteral("camMachineChanger"));
  const QString changerKind = text(body.value(QStringLiteral("tool_changer")).toObject(), "kind");
  changer->addItem(tr("By hand"), QStringLiteral("manual"));
  changer->addItem(tr("The controller's"), QStringLiteral("controller"));
  if (changerKind == QStringLiteral("macro")) {
    changer->addItem(tr("Driven by the program (rack)"), QStringLiteral("macro"));
  }
  changer->setCurrentIndex(std::max(0, changer->findData(changerKind)));
  changer->setToolTip(tr("Who changes the tools: the operator, or the controller's changer"));
  form->addRow(tr("Tool Changer"), changer);
  // The tool changer of a lathe is its turret.
  form->setRowVisible(changer, !lathe);
  // A lathe's own: the turret and the chuck (mitcad#2230).
  QJsonObject latheJson = body.value(QStringLiteral("lathe")).toObject();
  auto* turret = new QSpinBox;
  turret->setObjectName(QStringLiteral("camMachineTurret"));
  turret->setRange(1, 99);
  turret->setValue(latheJson.value(QStringLiteral("turret_stations")).toInt(12));
  turret->setToolTip(tr("The turret's stations: a lathe tool's number is its station"));
  form->addRow(tr("Turret Stations"), turret);
  QLineEdit* chuckDiameter = field(QStringLiteral("camMachineChuckDiameter"), mm(numberOf(latheJson, "chuck_diameter")),
                                   tr("The chuck's diameter, checked as a zone; 0: not checked"));
  QLineEdit* chuckLength = field(QStringLiteral("camMachineChuckLength"), mm(numberOf(latheJson, "chuck_length")),
                                 tr("How far the jaws reach out along the spindle from the face they grip at"));
  form->addRow(tr("Chuck Diameter"), chuckDiameter);
  form->addRow(tr("Chuck Length"), chuckLength);
  // The tool change position by the controller's own G30 in place of a
  // rapid to the setup's change position (mitcad#2765), kept with the lathe.
  auto* changeG30 = new QCheckBox(tr("Tool change position by G30"));
  changeG30->setObjectName(QStringLiteral("camMachineChangeG30"));
  changeG30->setChecked(latheJson.value(QStringLiteral("change_g30")).toBool());
  changeG30->setToolTip(tr("The program goes to the controller's G30 position to change tools and at the end"));
  form->addRow(QString(), changeG30);
  form->setRowVisible(turret, lathe);
  form->setRowVisible(chuckDiameter, lathe);
  form->setRowVisible(chuckLength, lathe);
  form->setRowVisible(changeG30, lathe);
  // A lathe's C axis and live tools (mitcad#2067): the live spindle's speed
  // and the builder's codes, each one block (the C axis's on and off
  // blocks separated by ";"), {rpm} in the live spindle's.
  const QJsonObject millTurn = latheJson.value(QStringLiteral("mill_turn")).toObject();
  auto* liveTools = new QCheckBox(tr("C axis and live tools"));
  liveTools->setObjectName(QStringLiteral("camMachineLiveTools"));
  liveTools->setChecked(latheMills(body));
  liveTools->setToolTip(tr("The spindle holds the part as a C axis while driven tools on the turret mill and drill"));
  form->addRow(QString(), liveTools);
  const auto code = [&millTurn](const char* key, const QString& fallback) {
    const QJsonValue value = millTurn.value(QLatin1String(key));
    if (value.isArray()) {
      QStringList lines;
      for (const QJsonValue& line : value.toArray()) {
        lines << line.toString();
      }
      return lines.join(QStringLiteral("; "));
    }
    return value.isString() ? value.toString() : fallback;
  };
  QLineEdit* liveMaxRpm =
      field(QStringLiteral("camMachineLiveMaxRpm"),
            millTurn.contains(QStringLiteral("live_max_rpm")) ? plain(numberOf(millTurn, "live_max_rpm"))
                                                              : QStringLiteral("6000"),
            tr("The live tools' fastest speed"));
  form->addRow(tr("Highest Live Tool Speed (rpm)"), liveMaxRpm);
  QLineEdit* cOn = field(QStringLiteral("camMachineCAxisOn"), code("c_axis_on", QStringLiteral("M154; G28 H0.")),
                         tr("The blocks that switch the spindle to its C axis, separated by ;"));
  form->addRow(tr("C Axis On"), cOn);
  QLineEdit* cOff = field(QStringLiteral("camMachineCAxisOff"), code("c_axis_off", QStringLiteral("M155")),
                          tr("The blocks that switch it back to turning, separated by ;"));
  form->addRow(tr("C Axis Off"), cOff);
  QLineEdit* cClamp = field(QStringLiteral("camMachineCClamp"), code("c_clamp", QStringLiteral("M14")),
                            tr("Clamps the C axis where a hole is drilled"));
  form->addRow(tr("C Axis Clamp"), cClamp);
  QLineEdit* cUnclamp = field(QStringLiteral("camMachineCUnclamp"), code("c_unclamp", QStringLiteral("M15")));
  form->addRow(tr("C Axis Unclamp"), cUnclamp);
  QLineEdit* liveCw = field(QStringLiteral("camMachineLiveCw"), code("live_cw", QStringLiteral("M133 P{rpm}")),
                            tr("Starts the live tool forward; {rpm} is its speed"));
  form->addRow(tr("Live Tool Forward"), liveCw);
  QLineEdit* liveCcw = field(QStringLiteral("camMachineLiveCcw"), code("live_ccw", QStringLiteral("M134 P{rpm}")),
                             tr("Starts the live tool in reverse; {rpm} is its speed"));
  form->addRow(tr("Live Tool Reverse"), liveCcw);
  QLineEdit* liveStop = field(QStringLiteral("camMachineLiveStop"), code("live_stop", QStringLiteral("M135")));
  form->addRow(tr("Live Tool Stop"), liveStop);
  const QList<QWidget*> liveRows{liveMaxRpm, cOn, cOff, cClamp, cUnclamp, liveCw, liveCcw, liveStop};
  const auto showLive = [form, liveTools, liveRows, lathe] {
    for (QWidget* row : liveRows) {
      form->setRowVisible(row, lathe && liveTools->isChecked());
    }
  };
  form->setRowVisible(liveTools, lathe);
  // A Y axis and a B head for the live tools, a sub-spindle that takes
  // the part over (mitcad#2319); the travel's Y is the Y axis's.
  const QJsonObject latheAxes = latheJson.value(QStringLiteral("axes")).toObject();
  const auto axisBox = [&form, &latheAxes](const QString& objectName, const QString& label, const char* key,
                                            const QString& tip) {
    auto* box = new QCheckBox(label);
    box->setObjectName(objectName);
    box->setChecked(latheAxes.value(QLatin1String(key)).toBool());
    box->setToolTip(tip);
    form->addRow(QString(), box);
    return box;
  };
  QCheckBox* yAxis = axisBox(QStringLiteral("camMachineYAxis"), tr("Y axis"), "y",
                             tr("The turret moves in Y: live tools mill on planes off the spindle axis"));
  QCheckBox* bHead = axisBox(QStringLiteral("camMachineBHead"), tr("B head"), "b",
                             tr("A milling head that tilts about Y: live tools cut tilted planes"));
  // The B head's clamp codes (mitcad#2375), with the B head.
  QLineEdit* bClamp = field(QStringLiteral("camMachineBClamp"), code("b_clamp", QStringLiteral("M107")),
                            tr("Clamps the B head where it is tilted"));
  form->addRow(tr("B Head Clamp"), bClamp);
  QLineEdit* bUnclamp = field(QStringLiteral("camMachineBUnclamp"), code("b_unclamp", QStringLiteral("M108")),
                              tr("Frees the B head to tilt it"));
  form->addRow(tr("B Head Unclamp"), bUnclamp);
  QCheckBox* subSpindle = axisBox(QStringLiteral("camMachineSubSpindle"), tr("Sub-spindle"), "sub_spindle",
                                  tr("A second spindle that takes the part over and turns its back"));
  // The sub-spindle's own page (mitcad#2375): its speeds, travel and
  // chuck, and its codes, each one block (its C axis's on and off blocks
  // separated by ";"); the C axis's rows with the live tools.
  const QJsonObject subJson = latheJson.value(QStringLiteral("sub_spindle")).toObject();
  auto* subPage = new QWidget;
  auto* subForm = new QFormLayout(subPage);
  QLineEdit* subMinRpm = field(QStringLiteral("camMachineSubMinRpm"), plain(numberOf(subJson, "min_rpm")),
                               tr("The sub-spindle's slowest speed"));
  subForm->addRow(tr("Lowest Speed (rpm)"), subMinRpm);
  QLineEdit* subMaxRpm = field(QStringLiteral("camMachineSubMaxRpm"), plain(numberOf(subJson, "max_rpm")),
                               tr("The sub-spindle's fastest speed; 0: the main spindle's speeds"));
  subForm->addRow(tr("Highest Speed (rpm)"), subMaxRpm);
  const QJsonArray subTravel = subJson.value(QStringLiteral("travel")).toArray();
  QLineEdit* subTravelMin =
      field(QStringLiteral("camMachineSubTravelMin"), subTravel.size() == 2 ? mm(subTravel.at(0).toDouble()) : QString(),
            tr("The machine Z of its jaws' face nearest the main spindle; empty: its travel is not checked"));
  subForm->addRow(tr("Travel From Z"), subTravelMin);
  QLineEdit* subTravelMax =
      field(QStringLiteral("camMachineSubTravelMax"), subTravel.size() == 2 ? mm(subTravel.at(1).toDouble()) : QString(),
            tr("The machine Z of its jaws' face farthest from the main spindle"));
  subForm->addRow(tr("Travel To Z"), subTravelMax);
  QLineEdit* subChuck = field(QStringLiteral("camMachineSubChuckDiameter"), mm(numberOf(subJson, "chuck_diameter")),
                              tr("The sub-spindle's chuck diameter: no tool behind its jaws' face within it"));
  subForm->addRow(tr("Chuck Diameter"), subChuck);
  // Its body behind the jaws' face and where it waits (mitcad#2392): the
  // chuck's length, the housing's size (lengths of zero: without end).
  QLineEdit* subChuckLength = field(QStringLiteral("camMachineSubChuckLength"), mm(numberOf(subJson, "chuck_length")),
                                    tr("How far the chuck reaches back from its jaws' face; 0: without end"));
  subForm->addRow(tr("Chuck Length"), subChuckLength);
  QLineEdit* subHousingDiameter =
      field(QStringLiteral("camMachineSubHousingDiameter"), mm(numberOf(subJson, "housing_diameter")),
            tr("The diameter of the sub-spindle's housing behind its chuck; 0: not checked"));
  subForm->addRow(tr("Housing Diameter"), subHousingDiameter);
  QLineEdit* subHousingLength =
      field(QStringLiteral("camMachineSubHousingLength"), mm(numberOf(subJson, "housing_length")),
            tr("How far the housing reaches back from the chuck; 0: without end"));
  subForm->addRow(tr("Housing Length"), subHousingLength);
  const QJsonValue subPark = subJson.value(QStringLiteral("park"));
  QLineEdit* subParkZ = field(QStringLiteral("camMachineSubPark"), subPark.isDouble() ? mm(subPark.toDouble()) : QString(),
                              tr("The machine Z of its jaws' face while the main spindle cuts; empty: its travel's end"));
  subForm->addRow(tr("Waits at Z"), subParkZ);
  // Its own revolved profile and the turret's body round the tool, checked
  // against it (mitcad#2405): the profile's points "z, diameter" separated
  // by ";", the turret's X and Z from the tool, each both ends or neither.
  QStringList profileText;
  for (const QJsonValue& value : subJson.value(QStringLiteral("profile")).toArray()) {
    const QJsonArray point = value.toArray();
    profileText << QStringLiteral("%1, %2").arg(mm(point.at(0).toDouble()), mm(point.at(1).toDouble()));
  }
  QLineEdit* subProfile =
      field(QStringLiteral("camMachineSubProfile"), profileText.join(QStringLiteral("; ")),
            tr("Points of Z from the jaws' face and diameter, as 0, 80; 40, 80; separated by ;"));
  subForm->addRow(tr("Body Profile"), subProfile);
  // The turret's page, on every lathe (mitcad#2412): its body round the
  // tool, checked against the main chuck, the fixed zones, the sub-spindle
  // and the zones moving with it, and the bodies of single stations
  // ("station: X from, X to, Z from, Z to" separated by ";").
  auto* turretPage = new QWidget;
  auto* turretForm = new QFormLayout(turretPage);
  const QJsonObject turretJson = latheJson.value(QStringLiteral("turret_body")).toObject();
  const auto turretEnd = [&turretJson, &mm](const char* key, int end) {
    const QJsonArray range = turretJson.value(QLatin1String(key)).toArray();
    return range.size() == 2 ? mm(range.at(end).toDouble()) : QString();
  };
  QLineEdit* turretXMin = field(QStringLiteral("camMachineTurretXMin"), turretEnd("x", 0),
                                tr("Where the turret's body starts in X from the tool's point; empty: not checked"));
  turretForm->addRow(tr("Turret Body X From"), turretXMin);
  QLineEdit* turretXMax = field(QStringLiteral("camMachineTurretXMax"), turretEnd("x", 1),
                                tr("Where the turret's body ends in X from the tool's point"));
  turretForm->addRow(tr("Turret Body X To"), turretXMax);
  QLineEdit* turretZMin = field(QStringLiteral("camMachineTurretZMin"), turretEnd("z", 0),
                                tr("Where the turret's body starts in Z from the tool's point"));
  turretForm->addRow(tr("Turret Body Z From"), turretZMin);
  QLineEdit* turretZMax = field(QStringLiteral("camMachineTurretZMax"), turretEnd("z", 1),
                                tr("Where the turret's body ends in Z, away from the main spindle"));
  turretForm->addRow(tr("Turret Body Z To"), turretZMax);
  QStringList stationText;
  for (const QJsonValue& value : latheJson.value(QStringLiteral("station_bodies")).toArray()) {
    const QJsonObject station = value.toObject();
    const QJsonArray xs = station.value(QStringLiteral("x")).toArray();
    const QJsonArray zs = station.value(QStringLiteral("z")).toArray();
    stationText << QStringLiteral("%1: %2, %3, %4, %5")
                       .arg(station.value(QStringLiteral("station")).toInt())
                       .arg(mm(xs.at(0).toDouble()), mm(xs.at(1).toDouble()), mm(zs.at(0).toDouble()),
                            mm(zs.at(1).toDouble()));
  }
  QLineEdit* stationBodies =
      field(QStringLiteral("camMachineTurretStations"), stationText.join(QStringLiteral("; ")),
            tr("A station's own body, as 3: 0, 120, -30, 25 for X from, X to, Z from, Z to; separated by ;"));
  turretForm->addRow(tr("Station Bodies"), stationBodies);
  auto* subAxis = new QComboBox;
  subAxis->setObjectName(QStringLiteral("camMachineSubAxis"));
  for (const QString& letter : {QStringLiteral("A"), QStringLiteral("B"), QStringLiteral("E")}) {
    subAxis->addItem(letter, letter);
  }
  subAxis->setCurrentIndex(std::max(0, subAxis->findData(code("sub_axis", QStringLiteral("A")))));
  subAxis->setToolTip(tr("The letter of the sub-spindle's axis along Z; B only without a B head"));
  subForm->addRow(tr("Axis Letter"), subAxis);
  const auto subCode = [&subForm, &code](const QString& objectName, const QString& label, const char* key,
                                         const QString& fallback, const QString& tip) {
    QLineEdit* edit = field(objectName, code(key, fallback), tip);
    subForm->addRow(label, edit);
    return edit;
  };
  QLineEdit* syncOn = subCode(QStringLiteral("camMachineSyncOn"), tr("Synchronize Spindles"), "sync_on",
                              QStringLiteral("M213"), tr("Turns the sub-spindle with the main spindle"));
  QLineEdit* syncOff = subCode(QStringLiteral("camMachineSyncOff"), tr("Separate Spindles"), "sync_off",
                               QStringLiteral("M212"), tr("Lets the spindles turn on their own again"));
  QLineEdit* subChuckClose = subCode(QStringLiteral("camMachineSubChuckClose"), tr("Close Chuck"), "sub_chuck_close",
                                     QStringLiteral("M78"), tr("Closes the sub-spindle's chuck on the part"));
  QLineEdit* subChuckOpen = subCode(QStringLiteral("camMachineSubChuckOpen"), tr("Open Chuck"), "sub_chuck_open",
                                    QStringLiteral("M79"), tr("Opens the sub-spindle's chuck"));
  QLineEdit* mainChuckOpen = subCode(QStringLiteral("camMachineMainChuckOpen"), tr("Open Main Chuck"),
                                     "main_chuck_open", QStringLiteral("M69"),
                                     tr("Lets the main spindle's chuck go of the part when nothing parts it off"));
  QLineEdit* subCw = subCode(QStringLiteral("camMachineSubCw"), tr("Spindle Forward"), "sub_cw", QStringLiteral("M203"),
                             tr("Starts the sub-spindle forward"));
  QLineEdit* subCcw = subCode(QStringLiteral("camMachineSubCcw"), tr("Spindle Reverse"), "sub_ccw",
                              QStringLiteral("M204"), tr("Starts the sub-spindle in reverse"));
  QLineEdit* subStop = subCode(QStringLiteral("camMachineSubStop"), tr("Spindle Stop"), "sub_stop",
                               QStringLiteral("M205"), tr("Stops the sub-spindle"));
  QLineEdit* subCOn = subCode(QStringLiteral("camMachineSubCAxisOn"), tr("C Axis On"), "sub_c_axis_on",
                              QStringLiteral("M254; G28 H0."),
                              tr("The blocks that switch the sub-spindle to its C axis, separated by ;"));
  QLineEdit* subCOff = subCode(QStringLiteral("camMachineSubCAxisOff"), tr("C Axis Off"), "sub_c_axis_off",
                               QStringLiteral("M255"), tr("The blocks that switch it back to turning, separated by ;"));
  QLineEdit* subCClamp = subCode(QStringLiteral("camMachineSubCClamp"), tr("C Axis Clamp"), "sub_c_clamp",
                                 QStringLiteral("M114"), tr("Clamps the sub-spindle's C axis where a hole is drilled"));
  QLineEdit* subCUnclamp = subCode(QStringLiteral("camMachineSubCUnclamp"), tr("C Axis Unclamp"), "sub_c_unclamp",
                                   QStringLiteral("M115"), QString());
  // A control that mirrors only Z on the sub-spindle (mitcad#2392): the
  // live tools' Y and C written turned round there.
  auto* subMirror = new QCheckBox(tr("The control mirrors only Z"));
  subMirror->setObjectName(QStringLiteral("camMachineSubMirrorZ"));
  subMirror->setChecked(millTurn.value(QStringLiteral("sub_mirror_z_only")).toBool());
  subMirror->setToolTip(tr("On the sub-spindle X, Y and C keep the main spindle's directions"));
  subForm->addRow(QString(), subMirror);
  const auto showAxes = [form, subForm, liveTools, yAxis, bHead, bClamp, bUnclamp, subSpindle, subCOn, subCOff,
                         subCClamp, subCUnclamp, subMirror, travelY, lathe] {
    form->setRowVisible(yAxis, lathe && liveTools->isChecked());
    form->setRowVisible(bHead, lathe && liveTools->isChecked());
    form->setRowVisible(bClamp, lathe && liveTools->isChecked() && bHead->isChecked());
    form->setRowVisible(bUnclamp, lathe && liveTools->isChecked() && bHead->isChecked());
    form->setRowVisible(subSpindle, lathe);
    form->setRowVisible(travelY, !lathe || (liveTools->isChecked() && yAxis->isChecked()));
    for (QWidget* row : {static_cast<QWidget*>(subCOn), static_cast<QWidget*>(subCOff),
                         static_cast<QWidget*>(subCClamp), static_cast<QWidget*>(subCUnclamp),
                         static_cast<QWidget*>(subMirror)}) {
      subForm->setRowVisible(row, liveTools->isChecked());
    }
  };
  connect(liveTools, &QCheckBox::toggled, &dialog, showLive);
  connect(liveTools, &QCheckBox::toggled, &dialog, showAxes);
  connect(yAxis, &QCheckBox::toggled, &dialog, showAxes);
  connect(bHead, &QCheckBox::toggled, &dialog, showAxes);
  showLive();
  showAxes();
  qInfo().noquote() << QStringLiteral("CAM machine form: %1: %2")
                           .arg(text(machine, "id"), lathe ? QStringLiteral("lathe") : QStringLiteral("mill"));
  auto* message = new QLabel;
  message->setObjectName(QStringLiteral("camMachineMessage"));
  message->setWordWrap(true);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  auto* tabs = new QTabWidget;
  tabs->tabBar()->setObjectName(QStringLiteral("camMachineTabs"));
  tabs->addTab(machinePage, tr("Machine"));
  // The zones' Y on a lathe with a Y axis, as the form has it when a zone
  // is shown or edited (mitcad#2412).
  const auto latheYAxis = [lathe, liveTools, yAxis] { return lathe && liveTools->isChecked() && yAxis->isChecked(); };
  tabs->addTab(machineZonesPage(&dialog, zones, lathe, false, latheYAxis), tr("Keep-Out Zones"));
  // The sub-spindle's page, with the sub-spindle (mitcad#2375), and the
  // zones moving with it (mitcad#2392).
  const int subTab = tabs->addTab(subPage, tr("Sub-Spindle"));
  QJsonArray subZones = subJson.value(QStringLiteral("zones")).toArray();
  const int subZonesTab =
      tabs->addTab(machineZonesPage(&dialog, subZones, lathe, true, latheYAxis), tr("Sub-Spindle Zones"));
  // The turret's page on every lathe (mitcad#2412).
  const int turretTab = tabs->addTab(turretPage, tr("Turret"));
  tabs->setTabVisible(turretTab, lathe);
  const auto showSubTab = [tabs, subTab, subZonesTab, subSpindle, lathe] {
    tabs->setTabVisible(subTab, lathe && subSpindle->isChecked());
    tabs->setTabVisible(subZonesTab, lathe && subSpindle->isChecked());
  };
  connect(subSpindle, &QCheckBox::toggled, &dialog, showSubTab);
  showSubTab();
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(tabs);
  layout->addWidget(message);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
    // Every length as the design evaluates it: "600 mm", "24 in"; the
    // rows a lathe hides keep their values.
    const auto lengthOf = [this, message, tabs](QLineEdit* edit, const QString& label, bool zero, double* value) {
      if (!evaluate(edit->text(), QStringLiteral("length"), value) || *value < 0.0 || (!zero && *value <= 0.0)) {
        tabs->setCurrentIndex(0);
        message->setText(zero ? tr("%1: a length of zero or more.").arg(label)
                              : tr("%1: a length above zero.").arg(label));
        return false;
      }
      return true;
    };
    // Travel X, Y, Z, the nose's diameter and length, the fastest feed,
    // the rapid rate.
    double values[7] = {0.0, max.at(1).toDouble() - min.at(1).toDouble(), 0.0, numberOf(spindle, "nose_diameter"),
                        numberOf(spindle, "nose_length"), 0.0, 0.0};
    // A lathe's Y axis travels as far each way from the spindle axis
    // (mitcad#2319).
    const bool latheY = lathe && liveTools->isChecked() && yAxis->isChecked();
    if (!lengthOf(travelX, tr("Travel X"), false, &values[0]) ||
        ((!lathe || latheY) && !lengthOf(travelY, tr("Travel Y"), false, &values[1])) ||
        !lengthOf(travelZ, tr("Travel Z"), false, &values[2]) ||
        (!lathe && !lengthOf(noseDiameter, tr("Spindle Nose Diameter"), false, &values[3])) ||
        (!lathe && !lengthOf(noseLength, tr("Spindle Nose Length"), false, &values[4])) ||
        !lengthOf(maxFeed, tr("Fastest Feed per Minute"), false, &values[5]) ||
        !lengthOf(rapid, tr("Rapid Rate per Minute"), false, &values[6])) {
      return;
    }
    double chuck[2] = {};
    if (lathe && (!lengthOf(chuckDiameter, tr("Chuck Diameter"), true, &chuck[0]) ||
                  !lengthOf(chuckLength, tr("Chuck Length"), true, &chuck[1]))) {
      return;
    }
    double rpm[3] = {};
    const std::pair<QLineEdit*, QString> numbers[] = {{minRpm, tr("Lowest Spindle Speed (rpm)")},
                                                      {maxRpm, tr("Highest Spindle Speed (rpm)")},
                                                      {spinUp, tr("Spin-Up Time (s)")}};
    for (int i = 0; i < 3; ++i) {
      if (!evaluate(numbers[i].first->text(), QStringLiteral("unitless"), &rpm[i]) || rpm[i] < 0.0) {
        tabs->setCurrentIndex(0);
        message->setText(tr("%1: a number of zero or more.").arg(numbers[i].second));
        return;
      }
    }
    // The live spindle's speed (mitcad#2067).
    const bool mills = lathe && liveTools->isChecked();
    double liveRpm = 0.0;
    if (mills && (!evaluate(liveMaxRpm->text(), QStringLiteral("unitless"), &liveRpm) || liveRpm <= 0.0)) {
      tabs->setCurrentIndex(0);
      message->setText(tr("%1: a number above zero.").arg(tr("Highest Live Tool Speed (rpm)")));
      return;
    }
    // The sub-spindle's speeds, travel and chuck (mitcad#2375): its travel
    // both ends or neither, the lowest first.
    const bool sub = lathe && subSpindle->isChecked();
    double subRpm[2] = {};
    double subChuckDiameter = 0.0;
    double subEnds[2] = {};
    const bool subTravelSet = !subTravelMin->text().trimmed().isEmpty() || !subTravelMax->text().trimmed().isEmpty();
    // Its chuck's length, its housing's diameter and length, where it waits
    // (mitcad#2392).
    double subBody[3] = {};
    double subParkValue = 0.0;
    const bool subParkSet = !subParkZ->text().trimmed().isEmpty();
    // Its own profile and the turret's body round the tool (mitcad#2405).
    QJsonArray subProfilePoints;
    QLineEdit* const turretFields[] = {turretXMin, turretXMax, turretZMin, turretZMax};
    double turretEnds[4] = {};
    const bool turretSet = std::any_of(std::begin(turretFields), std::end(turretFields),
                                       [](const QLineEdit* edit) { return !edit->text().trimmed().isEmpty(); });
    if (sub) {
      const std::pair<QLineEdit*, QString> speeds[] = {{subMinRpm, tr("Lowest Speed (rpm)")},
                                                       {subMaxRpm, tr("Highest Speed (rpm)")}};
      for (int i = 0; i < 2; ++i) {
        if (!evaluate(speeds[i].first->text(), QStringLiteral("unitless"), &subRpm[i]) || subRpm[i] < 0.0) {
          tabs->setCurrentIndex(subTab);
          message->setText(tr("%1: a number of zero or more.").arg(speeds[i].second));
          return;
        }
      }
      if (subRpm[1] > 0.0 && subRpm[1] < subRpm[0]) {
        tabs->setCurrentIndex(subTab);
        message->setText(tr("The sub-spindle's highest speed must be at or above its lowest."));
        return;
      }
      if (!evaluate(subChuck->text(), QStringLiteral("length"), &subChuckDiameter) || subChuckDiameter < 0.0) {
        tabs->setCurrentIndex(subTab);
        message->setText(tr("%1: a length of zero or more.").arg(tr("Chuck Diameter")));
        return;
      }
      if (subTravelSet && (!evaluate(subTravelMin->text(), QStringLiteral("length"), &subEnds[0]) ||
                           !evaluate(subTravelMax->text(), QStringLiteral("length"), &subEnds[1]) ||
                           subEnds[0] > subEnds[1])) {
        tabs->setCurrentIndex(subTab);
        message->setText(tr("The sub-spindle's travel: from a Z up to a Z, or both left empty."));
        return;
      }
      // Its body and where it waits (mitcad#2392).
      const std::pair<QLineEdit*, QString> sizes[] = {{subChuckLength, tr("Chuck Length")},
                                                      {subHousingDiameter, tr("Housing Diameter")},
                                                      {subHousingLength, tr("Housing Length")}};
      for (int i = 0; i < 3; ++i) {
        if (!evaluate(sizes[i].first->text(), QStringLiteral("length"), &subBody[i]) || subBody[i] < 0.0) {
          tabs->setCurrentIndex(subTab);
          message->setText(tr("%1: a length of zero or more.").arg(sizes[i].second));
          return;
        }
      }
      if (subParkSet && !evaluate(subParkZ->text(), QStringLiteral("length"), &subParkValue)) {
        tabs->setCurrentIndex(subTab);
        message->setText(tr("%1: a machine Z, or left empty.").arg(tr("Waits at Z")));
        return;
      }
      // Its profile: points of a Z and a diameter, in order along Z
      // (mitcad#2405).
      for (const QString& entry : subProfile->text().split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
        if (entry.trimmed().isEmpty()) {
          continue;
        }
        const QStringList parts = entry.split(QLatin1Char(','));
        double point[2] = {};
        if (parts.size() != 2 || !evaluate(parts.at(0), QStringLiteral("length"), &point[0]) ||
            !evaluate(parts.at(1), QStringLiteral("length"), &point[1]) || point[1] < 0.0) {
          tabs->setCurrentIndex(subTab);
          message->setText(tr("%1: points of a Z and a diameter of zero or more, as 0, 80; 40, 80.")
                               .arg(tr("Body Profile")));
          return;
        }
        if (!subProfilePoints.isEmpty() && point[0] < subProfilePoints.last().toArray().at(0).toDouble()) {
          tabs->setCurrentIndex(subTab);
          message->setText(tr("%1: its points in order along Z.").arg(tr("Body Profile")));
          return;
        }
        subProfilePoints.append(QJsonArray{point[0], point[1]});
      }
      if (subProfilePoints.size() == 1) {
        tabs->setCurrentIndex(subTab);
        message->setText(tr("%1: two or more points, or left empty.").arg(tr("Body Profile")));
        return;
      }
    }
    // The turret's body: X and Z from the tool, all four or none; on every
    // lathe, on its own page (mitcad#2412).
    for (int i = 0; lathe && turretSet && i < 4; ++i) {
      if (!evaluate(turretFields[i]->text(), QStringLiteral("length"), &turretEnds[i])) {
        tabs->setCurrentIndex(turretTab);
        message->setText(tr("The turret's body: X and Z each from a lowest up to a highest, or all left empty."));
        return;
      }
    }
    if (lathe && turretSet && (turretEnds[0] > turretEnds[1] || turretEnds[2] > turretEnds[3])) {
      tabs->setCurrentIndex(turretTab);
      message->setText(tr("The turret's body: X and Z each from a lowest up to a highest, or all left empty."));
      return;
    }
    // The bodies of single stations (mitcad#2412): "station: X from, X to,
    // Z from, Z to" separated by ";", each range from its lowest.
    QJsonArray stationList;
    const QStringList stationEntries =
        lathe ? stationBodies->text().split(QLatin1Char(';'), Qt::SkipEmptyParts) : QStringList();
    for (const QString& entry : stationEntries) {
      if (entry.trimmed().isEmpty()) {
        continue;
      }
      const QStringList head = entry.split(QLatin1Char(':'));
      const QStringList parts = head.size() == 2 ? head.at(1).split(QLatin1Char(',')) : QStringList();
      bool numbered = false;
      const int number = head.size() == 2 ? head.at(0).trimmed().toInt(&numbered) : 0;
      double ends[4] = {};
      bool read = numbered && parts.size() == 4;
      for (int i = 0; read && i < 4; ++i) {
        read = evaluate(parts.at(i), QStringLiteral("length"), &ends[i]);
      }
      if (!read || ends[0] > ends[1] || ends[2] > ends[3]) {
        tabs->setCurrentIndex(turretTab);
        message->setText(tr("%1: each a station and its X from, X to, Z from and Z to, as 3: 0, 120, -30, 25.")
                             .arg(tr("Station Bodies")));
        return;
      }
      stationList.append(QJsonObject{{QStringLiteral("station"), number},
                                     {QStringLiteral("x"), QJsonArray{ends[0], ends[1]}},
                                     {QStringLiteral("z"), QJsonArray{ends[2], ends[3]}}});
    }
    const double x0 = min.at(0).toDouble();
    const double y0 = latheY ? -0.5 * values[1] : min.at(1).toDouble();
    const double z1 = max.at(2).toDouble();
    body.insert(QStringLiteral("name"), name->text().trimmed());
    body.insert(QStringLiteral("controller"), controller->currentData().toString());
    // The travel keeps its corner: X and Y from their lowest, Z down from
    // its highest (the spindle's top; a lathe's end away from the chuck).
    // A lathe's Y is unused and stays as it is.
    body.insert(QStringLiteral("travel"),
                QJsonObject{{QStringLiteral("min"), QJsonArray{x0, y0, z1 - values[2]}},
                            {QStringLiteral("max"), QJsonArray{x0 + values[0], y0 + values[1], z1}}});
    spindle.insert(QStringLiteral("min_rpm"), rpm[0]);
    spindle.insert(QStringLiteral("max_rpm"), rpm[1]);
    spindle.insert(QStringLiteral("spin_up_seconds"), rpm[2]);
    spindle.insert(QStringLiteral("nose_diameter"), values[3]);
    spindle.insert(QStringLiteral("nose_length"), values[4]);
    body.insert(QStringLiteral("spindle"), spindle);
    body.insert(QStringLiteral("max_feed"), values[5]);
    body.insert(QStringLiteral("rapid_feed"), values[6]);
    body.insert(QStringLiteral("zones"), zones);
    if (!lathe && changer->currentData().toString() != changerKind) {
      body.insert(QStringLiteral("tool_changer"),
                  QJsonObject{{QStringLiteral("kind"), changer->currentData().toString()}});
    }
    if (lathe) {
      latheJson.insert(QStringLiteral("turret_stations"), turret->value());
      latheJson.insert(QStringLiteral("chuck_diameter"), chuck[0]);
      latheJson.insert(QStringLiteral("chuck_length"), chuck[1]);
      // Written only when set (mitcad#2765).
      if (changeG30->isChecked()) {
        latheJson.insert(QStringLiteral("change_g30"), true);
      } else {
        latheJson.remove(QStringLiteral("change_g30"));
      }
      // The C axis and the live tools, with their codes (mitcad#2067).
      QJsonObject axes = latheJson.value(QStringLiteral("axes")).toObject();
      axes.insert(QStringLiteral("c"), mills);
      axes.insert(QStringLiteral("live_tools"), mills);
      // The Y axis and the B head mill with the live tools (mitcad#2319).
      axes.insert(QStringLiteral("y"), mills && yAxis->isChecked());
      axes.insert(QStringLiteral("b"), mills && bHead->isChecked());
      axes.insert(QStringLiteral("sub_spindle"), subSpindle->isChecked());
      latheJson.insert(QStringLiteral("axes"), axes);
      if (mills || sub) {
        const auto blocks = [](const QLineEdit* edit) {
          QJsonArray out;
          for (const QString& line : edit->text().split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
            if (!line.trimmed().isEmpty()) {
              out.append(line.trimmed());
            }
          }
          return out;
        };
        const auto one = [](const QLineEdit* edit) { return edit->text().trimmed(); };
        QJsonObject codes = millTurn;
        if (mills) {
          codes.insert(QStringLiteral("live_max_rpm"), liveRpm);
          codes.insert(QStringLiteral("c_axis_on"), blocks(cOn));
          codes.insert(QStringLiteral("c_axis_off"), blocks(cOff));
          codes.insert(QStringLiteral("c_clamp"), one(cClamp));
          codes.insert(QStringLiteral("c_unclamp"), one(cUnclamp));
          codes.insert(QStringLiteral("live_cw"), one(liveCw));
          codes.insert(QStringLiteral("live_ccw"), one(liveCcw));
          codes.insert(QStringLiteral("live_stop"), one(liveStop));
          // The B head's clamp (mitcad#2375).
          codes.insert(QStringLiteral("b_clamp"), one(bClamp));
          codes.insert(QStringLiteral("b_unclamp"), one(bUnclamp));
        }
        // The sub-spindle's codes, its C axis's with the live tools
        // (mitcad#2375).
        if (sub) {
          codes.insert(QStringLiteral("sub_axis"), subAxis->currentData().toString());
          codes.insert(QStringLiteral("sync_on"), one(syncOn));
          codes.insert(QStringLiteral("sync_off"), one(syncOff));
          codes.insert(QStringLiteral("sub_chuck_close"), one(subChuckClose));
          codes.insert(QStringLiteral("sub_chuck_open"), one(subChuckOpen));
          codes.insert(QStringLiteral("main_chuck_open"), one(mainChuckOpen));
          codes.insert(QStringLiteral("sub_cw"), one(subCw));
          codes.insert(QStringLiteral("sub_ccw"), one(subCcw));
          codes.insert(QStringLiteral("sub_stop"), one(subStop));
          if (mills) {
            codes.insert(QStringLiteral("sub_c_axis_on"), blocks(subCOn));
            codes.insert(QStringLiteral("sub_c_axis_off"), blocks(subCOff));
            codes.insert(QStringLiteral("sub_c_clamp"), one(subCClamp));
            codes.insert(QStringLiteral("sub_c_unclamp"), one(subCUnclamp));
            // A control that mirrors only Z there (mitcad#2392).
            codes.insert(QStringLiteral("sub_mirror_z_only"), subMirror->isChecked());
          }
        }
        latheJson.insert(QStringLiteral("mill_turn"), codes);
      }
      // The sub-spindle's speeds, travel and chuck (mitcad#2375); a hidden
      // page keeps the stored values.
      if (sub) {
        QJsonObject subData;
        if (subRpm[0] > 0.0) {
          subData.insert(QStringLiteral("min_rpm"), subRpm[0]);
        }
        if (subRpm[1] > 0.0) {
          subData.insert(QStringLiteral("max_rpm"), subRpm[1]);
        }
        if (subTravelSet) {
          subData.insert(QStringLiteral("travel"), QJsonArray{subEnds[0], subEnds[1]});
        }
        if (subChuckDiameter > 0.0) {
          subData.insert(QStringLiteral("chuck_diameter"), subChuckDiameter);
        }
        // Its body, where it waits and the zones moving with it
        // (mitcad#2392).
        const char* const bodyKeys[] = {"chuck_length", "housing_diameter", "housing_length"};
        for (int i = 0; i < 3; ++i) {
          if (subBody[i] > 0.0) {
            subData.insert(QString::fromLatin1(bodyKeys[i]), subBody[i]);
          }
        }
        if (subParkSet) {
          subData.insert(QStringLiteral("park"), subParkValue);
        }
        if (!subZones.isEmpty()) {
          subData.insert(QStringLiteral("zones"), subZones);
        }
        // Its own profile and the turret's body round the tool
        // (mitcad#2405).
        if (!subProfilePoints.isEmpty()) {
          subData.insert(QStringLiteral("profile"), subProfilePoints);
        }
        latheJson.insert(QStringLiteral("sub_spindle"), subData);
      }
      // The turret's body and those of single stations, on every lathe
      // (mitcad#2405, mitcad#2412).
      if (turretSet) {
        latheJson.insert(QStringLiteral("turret_body"),
                         QJsonObject{{QStringLiteral("x"), QJsonArray{turretEnds[0], turretEnds[1]}},
                                     {QStringLiteral("z"), QJsonArray{turretEnds[2], turretEnds[3]}}});
      } else {
        latheJson.remove(QStringLiteral("turret_body"));
      }
      if (!stationList.isEmpty()) {
        latheJson.insert(QStringLiteral("station_bodies"), stationList);
      } else {
        latheJson.remove(QStringLiteral("station_bodies"));
      }
      body.insert(QStringLiteral("lathe"), latheJson);
    }
    qInfo().noquote() << QStringLiteral("CAM machine form accepted: %1: %2")
                             .arg(text(machine, "id"), mills ? QStringLiteral("live tools on a C axis")
                                                             : lathe ? QStringLiteral("lathe")
                                                                     : QStringLiteral("mill"));
    dialog.accept();
  });
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  QJsonObject put = machine;
  put.remove(QStringLiteral("used_by"));
  put.insert(QStringLiteral("machine"), body);
  const QString id = text(machine, "id");
  if (run({{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")}, {QStringLiteral("machine"), put}},
          tr("Could not change the machine"), QStringLiteral("edit machine"))) {
    qInfo().noquote() << QStringLiteral("CAM machine set: %1").arg(id);
    selectMachine(id);
  }
}

void CamMachinesDialog::deleteMachine() {
  const QString id = currentMachine();
  if (id.isEmpty()) {
    return;
  }
  // A library's file goes for good (no undo); designs keep their copies.
  if (inLibrary() &&
      sheetQuestion(this, windowTitle(),
                    tr("Delete %1 from the library? Designs that copied it keep their copies. This cannot be undone.")
                        .arg(text(machineJson(id).value(QStringLiteral("machine")).toObject(), "name")),
                    QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
    return;
  }
  if (run({{QStringLiteral("cmd"), QStringLiteral("cam_machine_delete")}, {QStringLiteral("machine"), id}},
          tr("Could not delete the machine"), QStringLiteral("delete machine"))) {
    qInfo().noquote() << QStringLiteral("CAM machine deleted: %1").arg(id);
    if (inLibrary() && m_host.library == QStringLiteral("user") && defaultMachine() == id) {
      // The default is gone from your library with it.
      setDefaultMachine(QString());
      qInfo().noquote() << QStringLiteral("CAM default machine: none");
    }
  }
}

void CamMachinesDialog::importMachine() {
  QJsonObject library;
  try {
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_library")}};
    if (!m_host.projectFolder.isEmpty()) {
      asked.insert(QStringLiteral("project"), m_host.projectFolder);
    }
    library = m_host.query(asked).toObject();
  } catch (const std::exception& e) {
    sheetWarning(this, windowTitle(), tr("Could not read the machine libraries:\n%1")
                                          .arg(modelMessage(userText(QString::fromUtf8(e.what())))));
    return;
  }
  QStringList labels;
  QList<QJsonObject> entries;
  for (const QJsonValue& value : library.value(QStringLiteral("machines")).toArray()) {
    const QJsonObject entry = value.toObject();
    // MitCad's example machines (mitcad#2901) after your library's and the
    // project's.
    const QString source = text(entry, "library");
    const QString where = source == QStringLiteral("project")    ? tr("This project")
                          : source == QStringLiteral("examples") ? tr("MitCad example")
                                                                 : tr("My library");
    labels << tr("%1 (%2), %3, version %4")
                  .arg(text(entry, "name"), text(entry, "controller"), where)
                  .arg(entry.value(QStringLiteral("version")).toInt());
    entries << entry;
  }
  qInfo().noquote() << QStringLiteral("CAM machine library: %1").arg(labels.isEmpty() ? QStringLiteral("empty")
                                                                                       : labels.join(QStringLiteral(" | ")));
  if (entries.isEmpty()) {
    sheetInformation(this, windowTitle(), tr("Neither your library nor the project's has a machine yet."));
    return;
  }
  bool accepted = false;
  const QString chosen = dialogItem(this, tr("Import from Library"), tr("Machine:"), labels, 0, &accepted);
  const qsizetype index = labels.indexOf(chosen);
  if (!accepted || index < 0) {
    return;
  }
  const QJsonObject entry = entries.at(index);
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_from_library")},
                      {QStringLiteral("library"), text(entry, "library")},
                      {QStringLiteral("id"), text(entry, "id")}};
  if (!m_host.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  QJsonObject result;
  if (run(command, tr("Could not import the machine"), QStringLiteral("import"), &result)) {
    const QString id = result.value(QStringLiteral("machine")).toString(text(entry, "id"));
    qInfo().noquote() << QStringLiteral("CAM machine imported: %1 from %2 library").arg(id, text(entry, "library"));
    selectMachine(id);
  }
}

void CamMachinesDialog::saveMachine(const QString& libraryName) {
  const QString id = currentMachine();
  if (id.isEmpty()) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_to_library")},
                      {QStringLiteral("machine"), id},
                      {QStringLiteral("library"), libraryName}};
  if (!m_host.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  // A library entry of that id this machine did not come from: replaced
  // only when asked, else saved as a copy (mitcad#2839). Saving the entry
  // it came from again is its next version, as before.
  const QJsonObject origin = machineJson(id).value(QStringLiteral("origin")).toObject();
  const bool fromThere = text(origin, "library") == libraryName && text(origin, "id") == id;
  if (!fromThere) {
    QJsonArray entries;
    try {
      QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_library")}};
      if (!m_host.projectFolder.isEmpty()) {
        asked.insert(QStringLiteral("project"), m_host.projectFolder);
      }
      entries = m_host.query(asked).toObject().value(QStringLiteral("machines")).toArray();
    } catch (const std::exception& e) {
      qInfo().noquote() << QStringLiteral("CAM machine library not read: %1").arg(QString::fromUtf8(e.what()));
    }
    QStringList ids;
    QString existing;
    for (const QJsonValue& value : std::as_const(entries)) {
      if (text(value.toObject(), "library") != libraryName) {
        continue;
      }
      ids << text(value.toObject(), "id");
      if (ids.last() == id) {
        existing = text(value.toObject(), "name");
      }
    }
    if (!existing.isEmpty()) {
      QMessageBox box(QMessageBox::Question, windowTitle(),
                      tr("%1 has a machine %2 of that name already. Replace it with this machine, or save this one "
                         "as a copy beside it?")
                          .arg(libraryName == QStringLiteral("project") ? tr("This project's library")
                                                                        : tr("Your library"),
                               existing),
                      QMessageBox::NoButton, this);
      QPushButton* replace = box.addButton(tr("Replace It"), QMessageBox::DestructiveRole);
      replace->setObjectName(QStringLiteral("camReplaceMachine"));
      QPushButton* copy = box.addButton(tr("Save as a Copy"), QMessageBox::AcceptRole);
      copy->setObjectName(QStringLiteral("camSaveMachineCopy"));
      box.addButton(QMessageBox::Cancel);
      box.setDefaultButton(copy);
      qInfo().noquote() << QStringLiteral("CAM machine save asked: %1 in %2 library").arg(id, libraryName);
      prepareModal(&box);
      execDialog(&box);
      if (box.clickedButton() == copy) {
        QString copyId = id + QStringLiteral("-2");
        for (int n = 3; ids.contains(copyId); ++n) {
          copyId = QStringLiteral("%1-%2").arg(id).arg(n);
        }
        command.insert(QStringLiteral("as_id"), copyId);
      } else if (box.clickedButton() != replace) {
        qInfo().noquote() << QStringLiteral("CAM machine save cancelled: %1").arg(id);
        return;
      }
    }
  }
  QJsonObject result;
  if (run(command, tr("Could not save the machine"), QStringLiteral("save"), &result)) {
    qInfo().noquote() << QStringLiteral("CAM machine saved: %1 to %2 library: %3, version %4")
                             .arg(id, libraryName, result.value(QStringLiteral("path")).toString())
                             .arg(result.value(QStringLiteral("version")).toInt());
    sheetInformation(this, windowTitle(),
                     tr("Saved %1 to %2 as version %3.")
                         .arg(text(machineJson(id).value(QStringLiteral("machine")).toObject(), "name"),
                              libraryName == QStringLiteral("project") ? tr("this project's library") : tr("your library"))
                         .arg(result.value(QStringLiteral("version")).toInt()));
  }
}

QString CamMachinesDialog::defaultMachine() {
  return QSettings().value(QStringLiteral("cam/defaultMachine")).toString();
}

void CamMachinesDialog::setDefaultMachine(const QString& id) {
  QSettings settings;
  if (id.isEmpty()) {
    settings.remove(QStringLiteral("cam/defaultMachine"));
  } else {
    settings.setValue(QStringLiteral("cam/defaultMachine"), id);
  }
}

void CamMachinesDialog::setDefault(bool on) {
  const QString id = currentMachine();
  if (id.isEmpty()) {
    return;
  }
  if (!on) {
    setDefaultMachine(QString());
    qInfo().noquote() << QStringLiteral("CAM default machine: none");
    showMachine();
    return;
  }
  // Your library's window: the entry is the default as it is.
  if (inLibrary()) {
    setDefaultMachine(id);
    qInfo().noquote() << QStringLiteral("CAM default machine: %1 in your library, version %2")
                             .arg(id)
                             .arg(machineJson(id).value(QStringLiteral("version")).toInt());
    showMachine();
    return;
  }
  // Saved as it is now, so that the default is what the window shows: as
  // the library entry it came from when that is one of your library, else
  // under its own id (an undo step, the design's copy then names it as its
  // origin).
  const QJsonObject origin = machineJson(id).value(QStringLiteral("origin")).toObject();
  const QString library =
      text(origin, "library") == QStringLiteral("user") && !text(origin, "id").isEmpty() ? text(origin, "id") : id;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_to_library")},
                      {QStringLiteral("machine"), id},
                      {QStringLiteral("library"), QStringLiteral("user")}};
  if (library != id) {
    command.insert(QStringLiteral("as_id"), library);
  }
  QJsonObject result;
  if (!run(command, tr("Could not save the machine to your library"), QStringLiteral("default"), &result)) {
    showMachine();
    return;
  }
  setDefaultMachine(library);
  qInfo().noquote() << QStringLiteral("CAM default machine: %1 in your library, version %2")
                           .arg(library)
                           .arg(result.value(QStringLiteral("version")).toInt());
  showMachine();
}

void CamMachinesDialog::addTool() {
  const QString id = currentMachine();
  const QJsonObject machine = machineJson(id);
  if (machine.isEmpty()) {
    return;
  }
  QList<int> taken;
  for (const QJsonValue& value : toolsOf(machine)) {
    taken << value.toObject().value(QStringLiteral("number")).toInt();
  }
  // Not a number operations wait for (their tool went away): a new tool
  // there would become theirs (mitcad#2839).
  const QList<int> waiting = waitingNumbers(m_host, id);
  int next = 1;
  while (taken.contains(next) || waiting.contains(next)) {
    ++next;
  }
  const std::optional<QJsonObject> tool =
      askTool(this, QJsonObject(), next, taken, isLathe(machine.value(QStringLiteral("machine")).toObject()),
              latheMills(machine.value(QStringLiteral("machine")).toObject()), m_host.query);
  if (!tool) {
    return;
  }
  const int number = tool->value(QStringLiteral("number")).toInt();
  if (waiting.contains(number) &&
      !operationsAllow({number}, tr("These operations have no tool %1; the new tool becomes theirs:").arg(number),
                       tr("Give the new tool the number %1 anyway?").arg(number))) {
    return;
  }
  m_select = {number};
  QJsonObject result;
  if (run({{QStringLiteral("cmd"), QStringLiteral("cam_tool_put")}, {QStringLiteral("machine"), id},
           {QStringLiteral("tool"), *tool}},
          tr("Could not add the tool"), QStringLiteral("add tool"), &result)) {
    const QJsonObject kept = result.value(QStringLiteral("tool")).toObject();
    qInfo().noquote() << QStringLiteral("CAM tool set: %1 T%2 %3")
                             .arg(id)
                             .arg(kept.value(QStringLiteral("number")).toInt())
                             .arg(text(kept, "name"));
    logToolOffset(id, kept);
  }
}

void CamMachinesDialog::editTool() {
  const QString id = currentMachine();
  const QList<int> chosen = selectedTools();
  // Several tools: what they share, changed together.
  if (chosen.size() > 1) {
    editTools();
    return;
  }
  const int number = chosen.isEmpty() ? currentTool() : chosen.first();
  const QJsonObject machine = machineJson(id);
  if (machine.isEmpty() || number <= 0) {
    return;
  }
  QJsonObject tool;
  QList<int> taken;
  for (const QJsonValue& value : toolsOf(machine)) {
    const int other = value.toObject().value(QStringLiteral("number")).toInt();
    if (other == number) {
      tool = value.toObject();
    } else {
      taken << other;
    }
  }
  const std::optional<QJsonObject> changed =
      askTool(this, tool, number, taken, isLathe(machine.value(QStringLiteral("machine")).toObject()),
              latheMills(machine.value(QStringLiteral("machine")).toObject()), m_host.query);
  if (!changed) {
    return;
  }
  const int newNumber = changed->value(QStringLiteral("number")).toInt();
  if (newNumber == number) {
    m_select = {number};
    QJsonObject result;
    if (run({{QStringLiteral("cmd"), QStringLiteral("cam_tool_put")}, {QStringLiteral("machine"), id},
             {QStringLiteral("tool"), *changed}},
            tr("Could not change the tool"), QStringLiteral("edit tool"), &result)) {
      qInfo().noquote() << QStringLiteral("CAM tool set: %1 T%2 %3")
                               .arg(id)
                               .arg(number)
                               .arg(text(result.value(QStringLiteral("tool")).toObject(), "name"));
      logToolOffset(id, result.value(QStringLiteral("tool")).toObject());
    }
    return;
  }
  // Another number: the tool as the model keeps it (its values as typed
  // evaluated, `cam_tool_shape`), put in place of the old one together
  // with the operations that cut with it (they follow it), one step.
  const QList<int> waiting = waitingNumbers(m_host, id);
  if (waiting.contains(newNumber) &&
      !operationsAllow({newNumber}, tr("These operations have no tool %1; this tool would become theirs:").arg(newNumber),
                       tr("Give the tool the number %1 anyway?").arg(newNumber))) {
    return;
  }
  if (!operationsAllow({number}, tr("These operations cut with T%1 and will use it as T%2:").arg(number).arg(newNumber),
                       tr("Renumber the tool?"))) {
    return;
  }
  QJsonObject resolved;
  try {
    resolved = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_tool_shape")}, {QStringLiteral("tool"), *changed}})
                   .toObject()
                   .value(QStringLiteral("tool"))
                   .toObject();
  } catch (const std::exception& e) {
    const QString reason = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM machines: edit tool refused: %1").arg(reason);
    sheetWarning(this, windowTitle(),
                 QStringLiteral("%1:\n%2").arg(tr("Could not change the tool"), modelMessage(userText(reason))));
    return;
  }
  QJsonArray tools;
  for (const QJsonValue& value : toolsOf(machine)) {
    tools.append(value.toObject().value(QStringLiteral("number")).toInt() == number ? QJsonValue(resolved) : value);
  }
  QJsonObject put = putForm(machine);
  QJsonObject toolsJson = put.value(QStringLiteral("tools")).toObject();
  toolsJson.insert(QStringLiteral("tools"), tools);
  put.insert(QStringLiteral("tools"), toolsJson);
  m_select = {newNumber};
  if (putMachines(QJsonArray{put},
                  QJsonArray{QJsonObject{{QStringLiteral("machine"), id},
                                         {QStringLiteral("from"), number},
                                         {QStringLiteral("to"), newNumber}}},
                  tr("Could not change the tool's number"), QStringLiteral("renumber tool"), nullptr,
                  waiting.contains(newNumber) ? QList<int>{newNumber} : QList<int>{})) {
    qInfo().noquote() << QStringLiteral("CAM tool set: %1 T%2 %3 (was T%4)")
                             .arg(id)
                             .arg(newNumber)
                             .arg(text(resolved, "name"))
                             .arg(number);
    logToolOffset(id, resolved);
  }
}

void CamMachinesDialog::deleteTool() {
  const QString id = currentMachine();
  QList<int> numbers = selectedTools();
  if (numbers.isEmpty() && currentTool() > 0) {
    numbers = {currentTool()};
  }
  if (id.isEmpty() || numbers.isEmpty()) {
    return;
  }
  QStringList named;
  for (const int number : std::as_const(numbers)) {
    named << QStringLiteral("T%1").arg(number);
  }
  const QString list = named.mid(0, 12).join(QStringLiteral(", ")) + (named.size() > 12 ? QStringLiteral(", …") : QString());
  if (inLibrary() && sheetQuestion(this, windowTitle(),
                                   numbers.size() == 1
                                       ? tr("Delete tool %1 from the library? This cannot be undone.").arg(numbers.first())
                                       : tr("Delete %n tools (%1) from the library? This cannot be undone.", nullptr,
                                            static_cast<int>(numbers.size()))
                                             .arg(list),
                                   QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
    return;
  }
  if (!operationsAllow(numbers, tr("These operations cut with the tools to delete:"),
                       tr("Delete anyway? The operations then have no tool until you give them one."))) {
    return;
  }
  if (numbers.size() == 1) {
    if (run({{QStringLiteral("cmd"), QStringLiteral("cam_tool_delete")}, {QStringLiteral("machine"), id},
             {QStringLiteral("number"), numbers.first()}},
            tr("Could not delete the tool"), QStringLiteral("delete tool"))) {
      qInfo().noquote() << QStringLiteral("CAM tool deleted: %1 T%2").arg(id).arg(numbers.first());
    }
    return;
  }
  // All at once: one undo step in a design, one new version in a library.
  QJsonArray kept;
  for (const QJsonValue& value : toolsOf(machineJson(id))) {
    if (!numbers.contains(value.toObject().value(QStringLiteral("number")).toInt())) {
      kept.append(value);
    }
  }
  if (putTools(id, kept, tr("Could not delete the tools"), QStringLiteral("delete tools"))) {
    qInfo().noquote() << QStringLiteral("CAM tools deleted: %1 %2").arg(id, named.join(QLatin1Char(' ')));
  }
}

void CamMachinesDialog::openLibrary(const QString& library) {
  Host host = m_design;
  host.library = library;
  CamMachinesDialog dialog(std::move(host), this);
  qInfo().noquote() << QStringLiteral("CAM machine library opened: %1").arg(library);
  prepareModal(&dialog);
  execDialog(&dialog);
  qInfo().noquote() << QStringLiteral("CAM machine library closed: %1").arg(library);
  // Add to Design and Copy to Machine there changed the design.
  refresh();
}

void CamMachinesDialog::switchLibrary(const QString& library) {
  if (!inLibrary() || library == m_host.library || library.isEmpty()) {
    return;
  }
  saveTable();
  Host host = m_design;
  host.library = library;
  m_host = libraryHost(host);
  m_logged.clear();
  m_shown.clear();
  m_select.clear();
  m_status->setVisible(false);
  qInfo().noquote() << QStringLiteral("CAM machine library shown: %1").arg(library);
  refresh();
}

void CamMachinesDialog::duplicateMachine() {
  const QString id = currentMachine();
  QJsonObject machine = putForm(machineJson(id));
  if (machine.isEmpty()) {
    return;
  }
  QString copy = id + QStringLiteral("-copy");
  for (int n = 2; !machineJson(copy).isEmpty(); ++n) {
    copy = QStringLiteral("%1-copy-%2").arg(id).arg(n);
  }
  QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  body.insert(QStringLiteral("name"), tr("%1 (copy)").arg(text(body, "name")).left(120));
  machine.insert(QStringLiteral("id"), copy);
  machine.insert(QStringLiteral("machine"), body);
  if (run({{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")},
           {QStringLiteral("machine"), machine},
           {QStringLiteral("new"), true}},
          tr("Could not duplicate the machine"), QStringLiteral("duplicate machine"))) {
    qInfo().noquote() << QStringLiteral("CAM machine duplicated: %1 as %2").arg(id, copy);
    selectMachine(copy);
  }
}

void CamMachinesDialog::addToDesign() {
  const QString id = currentMachine();
  if (id.isEmpty() || !m_design.design) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_from_library")},
                      {QStringLiteral("library"), m_host.library},
                      {QStringLiteral("id"), id}};
  if (!m_design.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), m_design.projectFolder);
  }
  // A machine of the design by that id stays: the copy takes a free id.
  const QJsonArray designMachines = machinesOf(m_design);
  const auto inDesign = [&designMachines](const QString& wanted) {
    return std::any_of(designMachines.begin(), designMachines.end(),
                       [&wanted](const QJsonValue& value) { return text(value.toObject(), "id") == wanted; });
  };
  if (inDesign(id)) {
    QString free = id + QStringLiteral("-2");
    for (int n = 3; inDesign(free); ++n) {
      free = QStringLiteral("%1-%2").arg(id).arg(n);
    }
    command.insert(QStringLiteral("as_id"), free);
  }
  QJsonObject result;
  if (!m_design.run(command, &result)) {
    qInfo().noquote() << QStringLiteral("CAM machines: add to design refused: %1").arg(m_design.lastError());
    sheetWarning(this, windowTitle(), QStringLiteral("%1:\n%2").arg(tr("Could not add the machine to the design"),
                                                                     modelMessage(userText(m_design.lastError()))));
    return;
  }
  const QString added = result.value(QStringLiteral("machine")).toString(id);
  qInfo().noquote() << QStringLiteral("CAM machine imported: %1 from %2 library").arg(added, m_host.library);
  tell(tr("Added %1 to the design.").arg(text(machineJson(id).value(QStringLiteral("machine")).toObject(), "name")));
}

void CamMachinesDialog::tell(const QString& said) {
  m_status->setText(said);
  m_status->setVisible(!said.isEmpty());
}

} // namespace mitcad
