// SPDX-License-Identifier: MIT
// The Edit Tool dialog (CamToolEditor.hpp).
#include "CamToolEditor.hpp"
#include "CuttingGroups.hpp"
#include "CamMachinesDialog.hpp"
#include "CamMachinesShared.hpp"
#include "CamMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <map>
#include <memory>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDesktopServices>
#include <QDir>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QPushButton>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QHash>
#include <QHeaderView>
#include <QLocale>
#include <QTableWidget>
#include <QStackedWidget>
#include <QTabWidget>
#include <QTimer>
#include <QToolButton>
#include <QTransform>
#include <QUrl>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../framework/InputTurn.hpp"
#include "../print/LibraryPlaces.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

using namespace cammachines;

// ---------------------------------------------------------------------------
// The pictures

CamToolPicture::CamToolPicture(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("camToolPicture"));
  setMinimumSize(150, 170);
}

void CamToolPicture::setProfile(QList<QPointF> profile, double fluteLength) {
  m_profile = std::move(profile);
  m_flute = fluteLength;
  update();
}

void CamToolPicture::setHolder(QList<QPointF> holder, double stickOut) {
  m_holder = std::move(holder);
  m_stickOut = stickOut;
  update();
}

// A revolved outline (`[r, h]` from the axis up) mirrored about the axis,
// `base` mm above the tip.
static QPolygonF mirrored(const QList<QPointF>& profile, double axis, double tip, double scale, double base) {
  QPolygonF outline;
  for (const QPointF& point : profile) {
    outline << QPointF(axis + point.x() * scale, tip - (base + point.y()) * scale);
  }
  for (auto it = profile.crbegin(); it != profile.crend(); ++it) {
    outline << QPointF(axis - it->x() * scale, tip - (base + it->y()) * scale);
  }
  return outline;
}

void CamToolPicture::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  double radius = 0.0;
  double height = 0.0;
  for (const QPointF& point : m_profile) {
    radius = std::max(radius, point.x());
    height = std::max(height, point.y());
  }
  if (m_profile.size() < 2 || radius <= 0.0 || height <= 0.0) {
    painter.setPen(palette().color(QPalette::PlaceholderText));
    painter.drawText(rect(), Qt::AlignCenter | Qt::TextWordWrap, CamMachinesDialog::tr("No picture"));
    return;
  }
  // The holder above the tool, its nose at the stick-out.
  const bool holder = m_holder.size() >= 2;
  if (holder) {
    for (const QPointF& point : m_holder) {
      radius = std::max(radius, point.x());
      height = std::max(height, m_stickOut + point.y());
    }
  }
  const double margin = 10.0;
  const double scale = std::min((width() - 2 * margin) / (2 * radius), (this->height() - 2 * margin) / height);
  const double axis = width() / 2.0;
  const double tip = this->height() - margin - ((this->height() - 2 * margin) - height * scale) / 2.0;
  const QPolygonF outline = mirrored(m_profile, axis, tip, scale, 0.0);
  if (holder) {
    painter.setPen(QPen(palette().color(QPalette::Text), 1.0));
    painter.setBrush(palette().color(QPalette::Midlight));
    painter.drawPolygon(mirrored(m_holder, axis, tip, scale, m_stickOut));
  }
  painter.setPen(QPen(palette().color(QPalette::Text), 1.2));
  painter.setBrush(palette().color(QPalette::Mid));
  painter.drawPolygon(outline);
  if (m_flute > 0.0) {
    painter.save();
    painter.setClipRect(QRectF(0, tip - m_flute * scale, width(), m_flute * scale + margin));
    QColor flutes = palette().color(QPalette::Highlight);
    flutes.setAlpha(120);
    painter.setBrush(flutes);
    painter.drawPolygon(outline);
    painter.restore();
  }
}

CamInsertPicture::CamInsertPicture(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("camToolInsertPicture"));
  setMinimumSize(220, 200);
  setToolTip(CamMachinesDialog::tr("The insert on its holder from the controlled point, Z to the right and X up"));
}

// `[x, z]` points as (z, x).
static QPolygonF insertPolygon(const QJsonArray& points) {
  QPolygonF out;
  for (const QJsonValue& point : points) {
    const QJsonArray xz = point.toArray();
    out << QPointF(xz.at(1).toDouble(), xz.at(0).toDouble());
  }
  return out;
}

void CamInsertPicture::setCoded(bool coded) {
  m_coded = coded;
  update();
}

void CamInsertPicture::setOutline(const QJsonObject& outline) {
  m_insert = insertPolygon(outline.value(QStringLiteral("insert")).toArray());
  m_holder = insertPolygon(outline.value(QStringLiteral("holder")).toArray());
  update();
}

void CamInsertPicture::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.fillRect(rect(), palette().color(QPalette::Base));
  if (m_insert.isEmpty()) {
    painter.setPen(themeColor(ColorRole::TextSecondary, palette()));
    painter.drawText(rect().adjusted(12, 12, -12, -12), Qt::AlignCenter | Qt::TextWordWrap,
                     m_coded ? CamMachinesDialog::tr("Type an insert code, a holder code or the angles to see the tool")
                             : CamMachinesDialog::tr("No picture"));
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

// ---------------------------------------------------------------------------
// The dialog

namespace {

QString tr(const char* text) { return QCoreApplication::translate("mitcad", text); }

// The milling kinds, in the order the Kind list shows them.
const QStringList& millingKinds() {
  static const QStringList kinds = {
      QStringLiteral("flat"),        QStringLiteral("ball"),          QStringLiteral("bull"),
      QStringLiteral("face_mill"),   QStringLiteral("slot_mill"),     QStringLiteral("lollipop"),
      QStringLiteral("dovetail_mill"), QStringLiteral("tapered"),     QStringLiteral("chamfer"),
      QStringLiteral("engraver"),    QStringLiteral("countersink"),   QStringLiteral("spot_drill"),
      QStringLiteral("drill"),       QStringLiteral("reamer"),        QStringLiteral("tap"),
      QStringLiteral("thread_mill"), QStringLiteral("counterbore"),   QStringLiteral("boring_head"),
      QStringLiteral("probe")};
  return kinds;
}

// A router bit's profiles (the model's `RouterProfile`); a custom profile
// (points) is offered only for a bit that has one.
const QStringList& routerProfiles() {
  static const QStringList profiles{QStringLiteral("straight"), QStringLiteral("dovetail"), QStringLiteral("chamfer"),
                                    QStringLiteral("roundover"), QStringLiteral("cove"),     QStringLiteral("ogee"),
                                    QStringLiteral("bead")};
  return profiles;
}

QString routerProfileName(const QString& profile) {
  if (profile == QStringLiteral("straight")) return tr("Straight");
  if (profile == QStringLiteral("dovetail")) return tr("Dovetail");
  if (profile == QStringLiteral("chamfer")) return tr("V-groove / chamfer");
  if (profile == QStringLiteral("roundover")) return tr("Roundover");
  if (profile == QStringLiteral("cove")) return tr("Cove");
  if (profile == QStringLiteral("ogee")) return tr("Ogee");
  if (profile == QStringLiteral("bead")) return tr("Bead");
  return tr("Custom outline");
}

// The router profiles sized by a radius (or a custom outline): the bit's
// diameter follows from it, sent as 0.
bool routerOwnDiameter(const QString& profile) {
  return profile == QStringLiteral("roundover") || profile == QStringLiteral("cove") ||
         profile == QStringLiteral("ogee") || profile == QStringLiteral("bead") || profile == QStringLiteral("custom");
}

// A kind's own value: its key in the shape, a length or an angle (or a
// tick, or the tapered tip), required or with a default shown greyed.
struct KindField {
  const char* key;
  const char* label;
  enum Type { Length, Angle, Tick, Tip } type;
  bool required;
  const char* placeholder;
};

#define TRN(text) QT_TRANSLATE_NOOP("mitcad::CamMachinesDialog", text)

// By kind, a router bit's by "router:<profile>".
const std::map<QString, QList<KindField>>& kindFields() {
  static const std::map<QString, QList<KindField>> fields = {
      {QStringLiteral("bull"), {{"corner_radius", TRN("Corner Radius"), KindField::Length, true, ""}}},
      {QStringLiteral("face_mill"), {{"corner_radius", TRN("Corner Radius"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("slot_mill"), {{"corner_radius", TRN("Corner Radius"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("drill"), {{"point_angle", TRN("Point Angle"), KindField::Angle, false, "118"}}},
      {QStringLiteral("spot_drill"), {{"point_angle", TRN("Point Angle"), KindField::Angle, false, "90"}}},
      {QStringLiteral("chamfer"),
       {{"angle", TRN("Included Angle"), KindField::Angle, false, "90"},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("engraver"),
       {{"angle", TRN("Included Angle"), KindField::Angle, false, "30"},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("countersink"),
       {{"angle", TRN("Included Angle"), KindField::Angle, false, "90"},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("tapered"),
       {{"taper_angle", TRN("Taper Angle per Side"), KindField::Angle, false, "3"},
        {"tip", TRN("Tip"), KindField::Tip, false, ""},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("dovetail_mill"), {{"angle", TRN("Dovetail Angle"), KindField::Angle, false, "60"}}},
      {QStringLiteral("tap"),
       {{"pitch", TRN("Pitch"), KindField::Length, true, ""},
        {"tap_drill", TRN("Tap Drill"), KindField::Length, false, ""},
        {"left_hand", TRN("Left Hand"), KindField::Tick, false, ""},
        {"forming", TRN("Forming (No Flutes)"), KindField::Tick, false, ""}}},
      {QStringLiteral("thread_mill"),
       {{"angle", TRN("Thread Angle"), KindField::Angle, false, "60"},
        {"tip_radius", TRN("Tip Radius"), KindField::Length, false, TRN("Full profile")},
        {"pitch", TRN("Pitch"), KindField::Length, false, TRN("Empty: single form, any pitch")},
        {"left_hand", TRN("Left Hand"), KindField::Tick, false, ""}}},
      {QStringLiteral("counterbore"),
       {{"pilot_diameter", TRN("Pilot Diameter"), KindField::Length, true, ""},
        {"pilot_length", TRN("Pilot Length"), KindField::Length, true, ""}}},
      {QStringLiteral("boring_head"),
       {{"min_diameter", TRN("Smallest Bore"), KindField::Length, true, ""},
        {"max_diameter", TRN("Largest Bore"), KindField::Length, true, ""}}},
      // A CNC router bit uses its cutting tip diameter.
      {QStringLiteral("router:dovetail"), {{"angle", TRN("Side Angle"), KindField::Angle, false, "14"}}},
      {QStringLiteral("router:chamfer"), {{"angle", TRN("Side Angle"), KindField::Angle, false, "45"},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, ""}}},
      {QStringLiteral("router:roundover"), {{"radius", TRN("Profile Radius"), KindField::Length, true, ""},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, ""}}},
      {QStringLiteral("router:cove"), {{"radius", TRN("Profile Radius"), KindField::Length, true, ""},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, ""}}},
      {QStringLiteral("router:ogee"), {{"radius", TRN("Profile Radius"), KindField::Length, true, ""},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, ""}}},
      {QStringLiteral("router:bead"),
       {{"radius", TRN("Profile Radius"), KindField::Length, true, ""},
        {"quirk", TRN("Quirk"), KindField::Length, false, "0 mm"},
        {"tip_diameter", TRN("Tip Diameter"), KindField::Length, false, ""}}},
      // Lathe tools.
      {QStringLiteral("turning"), {{"nose_radius", TRN("Nose Radius"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("boring"), {{"nose_radius", TRN("Nose Radius"), KindField::Length, false, "0 mm"}}},
      {QStringLiteral("grooving"),
       {{"width", TRN("Width"), KindField::Length, true, ""},
        {"nose_radius", TRN("Nose Radius"), KindField::Length, false, "0 mm"},
        {"inside", TRN("Cuts in a Bore"), KindField::Tick, false, ""}}},
      {QStringLiteral("parting"), {{"width", TRN("Width"), KindField::Length, true, ""}}},
      {QStringLiteral("threading"),
       {{"angle", TRN("Thread Angle"), KindField::Angle, false, "60"},
        {"tip_radius", TRN("Tip Radius"), KindField::Length, false, TRN("Full profile")},
        {"inside", TRN("Cuts in a Bore"), KindField::Tick, false, ""}}},
  };
  return fields;
}

// The fields in the order they read best in.
const char* const kFieldOrder[] = {"width",       "nose_radius",    "corner_radius", "point_angle", "angle",
                                   "taper_angle", "tip",            "tip_diameter",  "tip_radius",  "radius",
                                   "quirk",       "pitch",          "tap_drill",     "left_hand",   "forming",
                                   "inside",      "pilot_diameter", "pilot_length",  "min_diameter", "max_diameter"};

// A length greyed in an empty field, the value it then has: "0 mm" in the
// design's unit; any other text as it is.
QString placeholderText(const KindField& field, const QString& unit) {
  if (field.type == KindField::Length && qstrcmp(field.placeholder, "0 mm") == 0) {
    return lengthToRead(0.0, unit);
  }
  return CamMachinesDialog::tr(field.placeholder);
}

QString numberText(const QJsonValue& value) { return value.isDouble() ? plain(value.toDouble()) : value.toString(); }

QLineEdit* edit(const char* name, const QString& placeholder = QString(), const QString& tip = QString()) {
  auto* e = new QLineEdit;
  e->setObjectName(QString::fromLatin1(name));
  e->setPlaceholderText(placeholder);
  e->setToolTip(tip);
  return e;
}

// A row for one of the design's materials with cutting values of its own
// (mitcad#7215) in the editor's lists: "design/<id>"; a cutting group's by
// its word.
const QString kDesignRow = QStringLiteral("design/");

QString rowName(const QString& key, const CamToolEditorOptions& options) {
  for (const auto& [id, name] : options.designMaterials) {
    if (key == kDesignRow + id) {
      return name;
    }
  }
  return key.startsWith(kDesignRow) ? key.mid(kDesignRow.size()) : cam::cuttingGroupName(key);
}

// A machine's limits as `cam_cutting_calculate` reads them, from the
// machine as stored (`{name, spindle, max_feed, rigidity, ...}`).
QJsonObject calculatorLimits(const QJsonObject& machine) {
  const QJsonObject spindle = machine.value(QStringLiteral("spindle")).toObject();
  QJsonObject limits{{QStringLiteral("min_rpm"), spindle.value(QStringLiteral("min_rpm")).toDouble()},
                     {QStringLiteral("max_rpm"), spindle.value(QStringLiteral("max_rpm")).toDouble()},
                     {QStringLiteral("max_feed"), machine.value(QStringLiteral("max_feed")).toDouble()}};
  if (machine.value(QStringLiteral("max_feed_z")).isDouble()) {
    limits.insert(QStringLiteral("max_feed_z"), machine.value(QStringLiteral("max_feed_z")));
  }
  if (spindle.value(QStringLiteral("power_kw")).isDouble()) {
    limits.insert(QStringLiteral("power_kw"), spindle.value(QStringLiteral("power_kw")));
  }
  if (machine.value(QStringLiteral("rigidity")).isString()) {
    limits.insert(QStringLiteral("rigidity"), machine.value(QStringLiteral("rigidity")));
  }
  return limits;
}

QString grouped(double value, int decimals = 0) { return QLocale::system().toString(value, 'f', decimals); }

// The calculator's answer in words: the speeds, then Vc, chip load and
// power small, then each cap or cut-back; lengths and feeds in `unit`, the
// design's.
QString calculatorText(const QJsonObject& answer, const QString& unit) {
  const QLocale locale = QLocale::system();
  const double size = lengthUnitSize(unit);
  QStringList lines;
  lines << unitsJoined(CamMachinesDialog::tr("Spindle Speed: %1 rpm"), "1")
               .arg(grouped(answer.value(QStringLiteral("spindle_rpm")).toDouble()))
        << CamMachinesDialog::tr("Feed: %1")
               .arg(roundedFeedInUnit(answer.value(QStringLiteral("feed")).toDouble(), unit, locale))
        << CamMachinesDialog::tr("Plunge Feed: %1")
               .arg(roundedFeedInUnit(answer.value(QStringLiteral("plunge_feed")).toDouble(), unit, locale));
  // The tool keeps only the speeds: the step down the power is worked out
  // for is said with it, not as a value of its own.
  QString small = unitsJoined(CamMachinesDialog::tr("Cutting speed %1, chip load %2 %3"), "2")
                      .arg(surfaceSpeedInUnit(answer.value(QStringLiteral("vc")).toDouble(), unit, locale),
                           QString::number(answer.value(QStringLiteral("chip_load")).toDouble() / size, 'g', 3), unit);
  if (answer.value(QStringLiteral("power_kw")).isDouble()) {
    const QJsonValue depth = answer.value(QStringLiteral("stepdown"));
    small += depth.isDouble() ? unitsJoined(CamMachinesDialog::tr(", power %1 kW in a full-width cut %2 %3 deep"), "12")
                                    .arg(grouped(answer.value(QStringLiteral("power_kw")).toDouble(), 1),
                                         grouped(depth.toDouble() / size, decimalsInUnit(1, unit)), unit)
                              : unitsJoined(CamMachinesDialog::tr(", power %1 kW"), "1")
                                    .arg(grouped(answer.value(QStringLiteral("power_kw")).toDouble(), 1));
  }
  lines << QString() << small;
  for (const QJsonValue& note : answer.value(QStringLiteral("notes")).toArray()) {
    lines << cam::camMessage(note.toString(), unit);
  }
  return lines.join(QLatin1Char('\n'));
}

} // namespace

// The calculator for a tool's row (`cam_cutting_calculate`): the work
// material and the machine picked, the answer shown; the row when Use is
// pressed.
std::optional<QJsonObject> calculateCamToolRow(QWidget* parent, const QJsonObject& tool,
                                               const CamToolEditorOptions& options) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camCuttingCalculator"));
  dialog.setWindowTitle(CamMachinesDialog::tr("Speeds and Feeds Calculator"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* intro = new QLabel(CamMachinesDialog::tr(
      "Conservative starting values for wet cutting (flood or mist), worked out for a full-width cut so that every "
      "operation with this tool can use them. An operation's own Calculate… gives its stepover and step down."));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  auto* form = new QFormLayout;
  auto* material = new QComboBox;
  material->setObjectName(QStringLiteral("camCalcMaterial"));
  for (const auto& [word, label] : cam::cuttingGroups()) {
    material->addItem(label, word);
  }
  // The design's own with values of their own: their rows stay in the design.
  for (const auto& [id, name] : options.designMaterials) {
    material->addItem(name, kDesignRow + id);
  }
  material->setCurrentIndex(std::max(0, material->findData(options.material)));
  auto* machine = new QComboBox;
  machine->setObjectName(QStringLiteral("camCalcMachine"));
  for (const auto& [label, json] : options.machines) {
    machine->addItem(label);
  }
  form->addRow(CamMachinesDialog::tr("Cutting Group"), material);
  material->setToolTip(CamMachinesDialog::tr("What the stock's material cuts like: the row holds for every material of the group"));
  form->addRow(CamMachinesDialog::tr("Machine"), machine);
  layout->addLayout(form);
  auto* result = new QLabel;
  result->setObjectName(QStringLiteral("camCalcResult"));
  result->setWordWrap(true);
  result->setTextInteractionFlags(Qt::TextSelectableByMouse);
  result->setMinimumHeight(150);
  layout->addWidget(result);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  auto* use = buttons->addButton(CamMachinesDialog::tr("Use"), QDialogButtonBox::AcceptRole);
  use->setObjectName(QStringLiteral("camCalcUse"));
  layout->addWidget(buttons);
  QJsonObject row;
  const auto calculate = [&] {
    row = {};
    use->setEnabled(false);
    if (options.machines.isEmpty()) {
      result->setText(CamMachinesDialog::tr("There is no machine to work it out for: add the tool to a machine's crib first."));
      return;
    }
    const QJsonObject limits = calculatorLimits(options.machines.at(machine->currentIndex()).second);
    const QString key = material->currentData().toString();
    const QJsonValue work = key.startsWith(kDesignRow)
                                ? QJsonValue(QJsonObject{{QStringLiteral("material"), key.mid(kDesignRow.size())}})
                                : QJsonValue(key);
    try {
      const QJsonObject answer = options
                                     .query({{QStringLiteral("query"), QStringLiteral("cam_cutting_calculate")},
                                             {QStringLiteral("material"), work},
                                             {QStringLiteral("tool"), tool},
                                             {QStringLiteral("machine"), limits}})
                                     .toObject();
      row = answer.value(QStringLiteral("row")).toObject();
      if (!row.isEmpty()) {
        row.insert(QStringLiteral("material"), key);
      }
      result->setText(calculatorText(answer, options.lengthUnit));
      use->setEnabled(!row.isEmpty());
      qInfo().noquote() << QStringLiteral("CAM calculator: %1 on %2: %3 rpm, %4 mm/min, plunge %5 mm/min%6")
                               .arg(material->currentData().toString(), machine->currentText())
                               .arg(row.value(QStringLiteral("spindle_rpm")).toDouble())
                               .arg(row.value(QStringLiteral("feed")).toDouble())
                               .arg(row.value(QStringLiteral("plunge_feed")).toDouble())
                               .arg(answer.value(QStringLiteral("notes")).toArray().isEmpty()
                                        ? QString()
                                        : QStringLiteral(" (%1)").arg(answer.value(QStringLiteral("notes")).toArray().first().toString()));
    } catch (const std::exception& e) {
      const QString reason = cam::camMessage(userText(QString::fromUtf8(e.what())), options.lengthUnit);
      result->setText(reason);
      qInfo().noquote() << QStringLiteral("CAM calculator refused: %1").arg(logname::text(withPlainSpaces(reason)));
    }
  };
  QObject::connect(material, &QComboBox::currentIndexChanged, &dialog, calculate);
  QObject::connect(machine, &QComboBox::currentIndexChanged, &dialog, calculate);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  calculate();
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || row.isEmpty()) {
    return std::nullopt;
  }
  return row;
}


std::optional<QJsonObject> editCamTool(QWidget* parent, const QJsonObject& tool, const CamToolEditorOptions& options) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camToolEditor"));
  dialog.setWindowTitle(options.title);
  dialog.resize(780, 540);
  auto* layout = new QVBoxLayout(&dialog);
  const bool lathe = options.lathe;
  // The design's unit (mitcad#6456): a stored length as a field shows it.
  const QString unit = options.lengthUnit;
  const auto lengthText = [&unit](const QJsonValue& value) {
    return value.isDouble() ? fieldLengthInUnit(value.toDouble(), unit) : value.toString();
  };

  // The kinds offered: a lathe's tools (and its live tools when it mills),
  // else the milling kinds and router bits. A tool of a kind not offered
  // (a lathe tool in a library, say) brings its group; one of a kind with
  // no fields here is offered as it is and kept with its values.
  const QJsonObject storedShape = tool.value(QStringLiteral("shape")).toObject();
  const QString storedKind = text(storedShape, "kind");
  QStringList kinds;
  if (lathe) {
    kinds = latheKinds();
    if (options.mills) {
      kinds += millingKinds();
    } else {
      // In a static holder on the spindle's axis, the part turning.
      kinds += {QStringLiteral("drill"), QStringLiteral("spot_drill"), QStringLiteral("countersink"),
                QStringLiteral("reamer"), QStringLiteral("tap")};
    }
  } else {
    kinds = millingKinds();
    kinds += QStringLiteral("router");
    if (options.library) {
      kinds += latheKinds();
    }
  }
  if (!storedKind.isEmpty() && !kinds.contains(storedKind)) {
    if (latheKinds().contains(storedKind)) {
      kinds += latheKinds();
    } else if (millingKinds().contains(storedKind) || storedKind == QStringLiteral("router")) {
      kinds += millingKinds();
      kinds += QStringLiteral("router");
    } else {
      kinds += storedKind;
    }
    kinds.removeDuplicates();
  }
  const bool keptKind = !storedKind.isEmpty() && !latheKinds().contains(storedKind) &&
                        !millingKinds().contains(storedKind) && storedKind != QStringLiteral("router");
  qInfo().noquote() << QStringLiteral("CAM tool dialog: %1 kinds: %2")
                           .arg(lathe ? QStringLiteral("lathe") : QStringLiteral("milling"),
                                kinds.join(QStringLiteral(", ")));

  // A crib entry's own values, and the library's put back.
  auto* ownRow = new QHBoxLayout;
  auto* ownLabel = new QLabel;
  ownLabel->setObjectName(QStringLiteral("camToolEditorOwn"));
  ownLabel->setWordWrap(true);
  auto* libraryValue = new QToolButton;
  libraryValue->setObjectName(QStringLiteral("camToolEditorLibraryValue"));
  libraryValue->setText(tr("Library Value"));
  libraryValue->setToolTip(tr("Puts the library tool's value back in a field; saved, it follows the library again"));
  libraryValue->setPopupMode(QToolButton::InstantPopup);
  auto* libraryMenu = new QMenu(libraryValue);
  libraryValue->setMenu(libraryMenu);
  ownRow->addWidget(ownLabel, 1);
  ownRow->addWidget(libraryValue);
  layout->addLayout(ownRow);

  // A machine's tool: its number (a lathe's turret station), a lathe
  // tool's own offset number, a live tool's holder on the turret.
  auto* machineRow = new QHBoxLayout;
  auto* number = new QSpinBox;
  number->setObjectName(QStringLiteral("camToolNumber"));
  number->setRange(1, lathe ? 99 : 999);
  number->setValue(options.number);
  number->setToolTip(lathe ? tr("The turret station the tool sits in, also its offset number unless one is given")
                           : tr("The tool number, also its place in a tool changer"));
  auto* offset = new QSpinBox;
  offset->setObjectName(QStringLiteral("camToolOffset"));
  offset->setRange(0, 99);
  offset->setSpecialValueText(tr("Same as station"));
  offset->setValue(tool.value(QStringLiteral("offset")).toInt(0));
  offset->setToolTip(tr("The controller's offset number for the tool's geometry and wear, 1 to 99"));
  auto* offsetLabel = new QLabel(tr("Offset Number"));
  auto* mount = new QComboBox;
  mount->setObjectName(QStringLiteral("camToolMount"));
  mount->addItem(tr("Axial: cuts the face"), QStringLiteral("axial"));
  mount->addItem(tr("Radial: cuts the diameter"), QStringLiteral("radial"));
  mount->addItem(tr("B head: tilts to any plane"), QStringLiteral("head"));
  mount->setCurrentIndex(std::max(0, mount->findData(text(tool, "mount"))));
  mount->setToolTip(tr("How the live tool's holder sits on the turret: along the spindle or across it"));
  auto* mountLabel = new QLabel(tr("Live Holder"));
  machineRow->addWidget(new QLabel(lathe ? tr("Turret Station") : tr("Number")));
  machineRow->addWidget(number);
  machineRow->addSpacing(16);
  machineRow->addWidget(offsetLabel);
  machineRow->addWidget(offset);
  machineRow->addSpacing(16);
  machineRow->addWidget(mountLabel);
  machineRow->addWidget(mount);
  machineRow->addStretch(1);
  auto* machineBox = new QWidget;
  machineBox->setLayout(machineRow);
  machineRow->setContentsMargins(0, 0, 0, 0);
  machineBox->setVisible(options.numbered);
  layout->addWidget(machineBox);

  auto* middle = new QHBoxLayout;
  auto* tabs = new QTabWidget;
  tabs->setObjectName(QStringLiteral("camToolEditorTabs"));
  middle->addWidget(tabs, 1);
  auto* pictures = new QStackedWidget;
  auto* picture = new CamToolPicture;
  auto* insertPicture = new CamInsertPicture;
  pictures->addWidget(picture);
  pictures->addWidget(insertPicture);
  middle->addWidget(pictures);
  layout->addLayout(middle, 1);
  auto* message = new QLabel;
  message->setObjectName(QStringLiteral("camToolEditorMessage"));
  message->setWordWrap(true);
  layout->addWidget(message);

  // Cutter.
  auto* cutterPage = new QWidget;
  auto* cutter = new QFormLayout(cutterPage);
  auto* kind = new QComboBox;
  kind->setObjectName(QStringLiteral("camToolShape"));
  for (const QString& k : std::as_const(kinds)) {
    kind->addItem(shapeName(k), k);
  }
  auto* routerProfile = new QComboBox;
  routerProfile->setObjectName(QStringLiteral("camToolRouterProfile"));
  for (const QString& p : routerProfiles()) {
    routerProfile->addItem(routerProfileName(p), p);
  }
  // A custom outline's points, kept as they are.
  const QJsonObject storedBit = storedShape.value(QStringLiteral("bit")).toObject();
  if (text(storedBit, "profile") == QStringLiteral("custom")) {
    routerProfile->addItem(routerProfileName(QStringLiteral("custom")), QStringLiteral("custom"));
  }
  // A grooving, parting or threading tool's holder or insert code: what it
  // says is filled in as it is typed. It is the tool's part number.
  auto* code = edit("camToolCode", tr("For example MGEHR 2020-3 or 16ER AG60"),
                    tr("The holder's or the insert's code, or both with a semicolon between: fills in the values"));
  auto* codeSaid = new QLabel;
  codeSaid->setObjectName(QStringLiteral("camToolCodeSaid"));
  codeSaid->setWordWrap(true);
  auto* name = edit("camToolName", tr("Empty: from the kind and size"));
  auto* diameterLabel = new QLabel(tr("Diameter"));
  auto* diameter = edit("camToolDiameter");
  auto* fluteLabel = new QLabel(tr("Flute Length"));
  auto* fluteLength = edit("camToolFluteLength");
  auto* flutes = new QSpinBox;
  flutes->setObjectName(QStringLiteral("camToolFlutes"));
  flutes->setRange(1, 40);
  flutes->setValue(2);
  cutter->addRow(tr("Kind"), kind);
  cutter->addRow(tr("Profile"), routerProfile);
  cutter->addRow(tr("Code"), code);
  cutter->addRow(codeSaid);
  cutter->addRow(tr("Name"), name);
  cutter->addRow(diameterLabel, diameter);
  cutter->addRow(fluteLabel, fluteLength);
  cutter->addRow(tr("Flutes"), flutes);
  // The smallest bore of a boring bar or an inside grooving or threading
  // tool, for the warning of an operation in a narrower one.
  auto* minBore = edit("camToolMinBore", tr("Empty: not checked, but for the bar's size"),
                       tr("The smallest bore the tool goes into, from the maker's table"));
  // The kinds' own values: one field per key, shown for the kinds that
  // have it.
  std::map<QString, QWidget*> kindWidgets;
  std::map<QString, QLabel*> kindLabels;
  for (const char* wanted : kFieldOrder) {
    const QString key = QString::fromLatin1(wanted);
    for (const auto& [k, list] : kindFields()) {
      for (const KindField& f : list) {
        if (key != QLatin1String(f.key) || kindWidgets.count(key) != 0) {
          continue;
        }
        QWidget* w = nullptr;
        if (f.type == KindField::Tick) {
          w = new QCheckBox;
        } else if (f.type == KindField::Tip) {
          auto* box = new QComboBox;
          box->addItem(tr("Flat"), QStringLiteral("flat"));
          box->addItem(tr("Ball"), QStringLiteral("ball"));
          w = box;
        } else {
          w = new QLineEdit;
        }
        w->setObjectName(QStringLiteral("camToolEditor_%1").arg(key));
        auto* label = new QLabel;
        cutter->addRow(label, w);
        kindWidgets[key] = w;
        kindLabels[key] = label;
      }
    }
  }
  cutter->addRow(tr("Smallest Bore"), minBore);
  tabs->addTab(cutterPage, tr("Cutter"));

  // Insert (a turning tool or boring bar): the ISO codes, the angles and
  // hand typed over them, the back angle. Only what is typed is sent; an
  // empty field is the code's value, shown greyed.
  const QJsonObject insertJson = tool.value(QStringLiteral("insert")).toObject();
  auto* insertPage = new QWidget;
  auto* insertForm = new QFormLayout(insertPage);
  auto* insertCode = edit("camToolInsertCode", QStringLiteral("CNMG 120408"),
                          tr("The insert's ISO code: its shape, size and corner radius"));
  auto* holderCode = edit("camToolHolderCode", QStringLiteral("PCLNR 2525 M12"),
                          tr("The holder's ISO code, or a boring bar's such as S25S-PCLNR 12"));
  auto* tipAngle = edit("camToolTipAngle", QString(), tr("The insert's tip angle in degrees; empty: the insert code's"));
  auto* approachAngle = edit("camToolApproachAngle", QString(),
                             tr("From the feed direction to the side cutting edge, in degrees; empty: the holder code's"));
  auto* hand = new QComboBox;
  hand->setObjectName(QStringLiteral("camToolHand"));
  hand->addItem(tr("From the holder code"), QString());
  hand->addItem(tr("Right hand"), QStringLiteral("right"));
  hand->addItem(tr("Left hand"), QStringLiteral("left"));
  hand->addItem(tr("Neutral"), QStringLiteral("neutral"));
  hand->setToolTip(tr("Which way the holder lies along the spindle; right hand without a holder code"));
  auto* backAngle = new QLabel;
  backAngle->setObjectName(QStringLiteral("camToolBackAngle"));
  backAngle->setWordWrap(true);
  backAngle->setToolTip(tr("The steepest wall falling towards the chuck that the tool can follow down"));
  auto* useCodes = new QPushButton(tr("Use Code Values"));
  useCodes->setObjectName(QStringLiteral("camToolUseCodes"));
  useCodes->setAutoDefault(false);
  useCodes->setToolTip(tr("Clears the typed angles, hand and nose radius so that the codes' values apply"));
  insertForm->addRow(tr("Insert Code"), insertCode);
  insertForm->addRow(tr("Holder Code"), holderCode);
  insertForm->addRow(tr("Insert Angle"), tipAngle);
  insertForm->addRow(tr("Approach Angle"), approachAngle);
  insertForm->addRow(tr("Hand"), hand);
  insertForm->addRow(tr("Back Angle"), backAngle);
  insertForm->addRow(QString(), useCodes);
  const int insertTab = tabs->addTab(insertPage, tr("Insert"));

  // Shaft.
  auto* shaftPage = new QWidget;
  auto* shaft = new QFormLayout(shaftPage);
  auto* shank = edit("camToolShank", tr("Empty: the diameter"));
  auto* hasNeck = new QCheckBox(tr("A narrower neck above the flutes"));
  hasNeck->setObjectName(QStringLiteral("camToolEditorHasNeck"));
  auto* neckDiameter = edit("camToolEditorNeckDiameter");
  auto* neckLength = edit("camToolEditorNeckLength");
  shaft->addRow(tr("Shank Diameter"), shank);
  shaft->addRow(tr("Neck"), hasNeck);
  shaft->addRow(tr("Neck Diameter"), neckDiameter);
  shaft->addRow(tr("Neck Length"), neckLength);
  const int shaftTab = tabs->addTab(shaftPage, tr("Shaft"));

  // Holder.
  auto* holderPage = new QWidget;
  auto* holderForm = new QFormLayout(holderPage);
  // A holder of the holder library by its name (taper, system and gauge
  // length: BT40-ER32-70), picked from its common holders or typed; any
  // other name is kept as written.
  auto* holder = edit("camToolHolder", tr("For example BT40-ER32-70, or any name"),
                      tr("Taper, system, gauge length in mm, as BT40-ER32-70, drawn in Simulate; any other name is "
                         "kept"));
  auto* holderPick = new QToolButton;
  holderPick->setObjectName(QStringLiteral("camToolHolderPick"));
  holderPick->setText(tr("Library"));
  holderPick->setToolTip(tr("Pick one of your holders or a common holder of the holder library"));
  holderPick->setPopupMode(QToolButton::InstantPopup);
  auto* holderMenu = new QMenu(holderPick);
  holderPick->setMenu(holderMenu);
  if (options.query) {
    try {
      const QJsonObject library = options.query({{QStringLiteral("query"), QStringLiteral("cam_holders")}}).toObject();
      // Holders of the user's own saved from parts first (TL6b): the
      // design's and the user's library's; how to add one when there are
      // none yet, and their folder.
      // By place as the CNC Libraries window lists them (mitcad#7226).
      const QJsonArray own = library.value(QStringLiteral("own")).toArray();
      QHash<QString, QMenu*> byPlace;
      for (const QString& place : writablePlaces(true, true)) {
        const bool any = std::any_of(own.begin(), own.end(), [&place](const QJsonValue& entry) {
          return text(entry.toObject(), "library") == place;
        });
        if (any || place == QStringLiteral("user")) {
          byPlace.insert(place, holderMenu->addMenu(placeName(place)));
        }
      }
      QMenu* mine = byPlace.value(QStringLiteral("user"));
      mine->setObjectName(QStringLiteral("camToolHolderMine"));
      for (const QJsonValue& entry : own) {
        const QJsonObject h = entry.toObject();
        const QString holderName = text(h, "name");
        QMenu* menu = byPlace.value(text(h, "library"), mine);
        menu->addAction(tr("%1 (gauge length %2, \u00d8%3)")
                            .arg(holderName, lengthToRead(h.value(QStringLiteral("gauge_length")).toDouble(), unit),
                                 lengthToRead(h.value(QStringLiteral("diameter")).toDouble(), unit)),
                        holder, [holder, holderName] { holder->setText(holderName); });
      }
      if (mine->isEmpty()) {
        QAction* none = mine->addAction(tr("None yet: right-click a holder body and choose Save as Holder…"));
        none->setEnabled(false);
      }
      const QString folder = text(library, "own_folder");
      if (!folder.isEmpty()) {
        mine->addSeparator();
        mine->addAction(tr("Open Holders Folder"), holder, [folder] {
          QDir().mkpath(folder);
          qInfo().noquote() << QStringLiteral("CAM holders folder opened: %1").arg(folder);
          QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
        });
      }
      holderMenu->addSeparator();
      holderMenu->addSection(placeName(QStringLiteral("mitcad")));
      QHash<QString, QMenu*> byTaper;
      for (const QJsonValue& entry : library.value(QStringLiteral("holders")).toArray()) {
        const QJsonObject h = entry.toObject();
        const QString taper = text(h, "taper");
        QMenu*& sub = byTaper[taper];
        if (sub == nullptr) {
          sub = holderMenu->addMenu(taper);
        }
        const QString holderName = text(h, "name");
        const QJsonArray grips = h.value(QStringLiteral("grips")).toArray();
        sub->addAction(tr("%1 (grips %2 to %3)")
                           .arg(holderName, fieldNumberInUnit(grips.at(0).toDouble(), unit),
                                lengthToRead(grips.at(1).toDouble(), unit)),
                       holder, [holder, holderName] { holder->setText(holderName); });
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM tool editor: no holder library: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  holderPick->setEnabled(!holderMenu->isEmpty());
  auto* holderRow = new QHBoxLayout;
  holderRow->addWidget(holder, 1);
  holderRow->addWidget(holderPick);
  auto* holderNote = new QLabel;
  holderNote->setObjectName(QStringLiteral("camToolHolderNote"));
  holderNote->setWordWrap(true);
  auto* stickOutLabel = new QLabel(tr("Stick-Out"));
  auto* stickOut = edit("camToolStickOut");
  holderForm->addRow(tr("Holder"), holderRow);
  holderForm->addRow(QString(), holderNote);
  holderForm->addRow(stickOutLabel, stickOut);
  tabs->addTab(holderPage, tr("Holder"));

  // Cutting data.
  auto* cuttingPage = new QWidget;
  auto* cuttingForm = new QFormLayout(cuttingPage);
  auto* rpm = edit("camToolRpm", QString(), tr("Spindle speed, revolutions per minute"));
  auto* feed = edit("camToolFeed", QString(), tr("Cutting feed, %1").arg(feedUnit(unit)));
  auto* plunge = edit("camToolPlunge", QString(), tr("Plunge feed, %1").arg(feedUnit(unit)));
  const QString feedLabel = tr("Feed (%1)").arg(feedUnit(unit));
  const QString plungeLabel = tr("Plunge Feed (%1)").arg(feedUnit(unit));
  cuttingForm->addRow(tr("Spindle Speed (rpm)"), rpm);
  cuttingForm->addRow(feedLabel, feed);
  cuttingForm->addRow(plungeLabel, plunge);
  cuttingForm->labelForField(feed)->setObjectName(QStringLiteral("camToolFeedLabel"));
  cuttingForm->labelForField(plunge)->setObjectName(QStringLiteral("camToolPlungeLabel"));
  auto* cuttingNote = new QLabel(tr("All three or none: the speeds of a setup without a Stock Material, or of one this "
                                    "tool has no row for."));
  cuttingNote->setWordWrap(true);
  cuttingForm->addRow(cuttingNote);
  // A row per cutting group: a setup whose Stock Material cuts like it takes
  // it. One for a material of the design with values of its own is by that
  // material's name (mitcad#7215).
  auto* rows = new QTableWidget(0, 4);
  rows->setObjectName(QStringLiteral("camToolCuttingRows"));
  rows->setHorizontalHeaderLabels({tr("Cutting Group"), tr("Spindle Speed (rpm)"), feedLabel, plungeLabel});
  rows->horizontalHeader()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
  rows->horizontalHeader()->setStretchLastSection(true);
  for (int column = 1; column < 3; ++column) {
    rows->horizontalHeader()->setSectionResizeMode(column, QHeaderView::ResizeToContents);
  }
  rows->verticalHeader()->setVisible(false);
  rows->setSelectionBehavior(QAbstractItemView::SelectRows);
  rows->setMinimumHeight(110);
  auto* calculate = new QPushButton(tr("Calculate…"));
  calculate->setObjectName(QStringLiteral("camToolCalculate"));
  calculate->setToolTip(tr("Work out a row for a work material with the speeds and feeds calculator"));
  auto* removeRow = new QPushButton(tr("Remove Row"));
  removeRow->setObjectName(QStringLiteral("camToolRemoveRow"));
  auto* rowButtons = new QHBoxLayout;
  rowButtons->addWidget(calculate);
  rowButtons->addWidget(removeRow);
  rowButtons->addStretch();
  cuttingForm->addRow(new QLabel(tr("Speeds per Cutting Group")));
  cuttingForm->addRow(rows);
  cuttingForm->addRow(rowButtons);
  // A speed or a feed of a row as its cell shows it: a feed in the design's
  // unit per minute, as the column's heading says.
  const auto cellText = [&unit](int column, double value) {
    return column == 1 ? plain(value) : fieldNumberInUnit(value, unit);
  };
  // Puts a row in, in place of the material's row if it has one. Each cell
  // keeps the row's own number: left as shown, it is sent back exactly.
  const auto setRow = [rows, cellText, &options](const QJsonObject& row) {
    const QString word = row.value(QStringLiteral("material")).toString();
    int at = rows->rowCount();
    for (int i = 0; i < rows->rowCount(); ++i) {
      if (rows->item(i, 0)->data(Qt::UserRole).toString() == word) {
        at = i;
      }
    }
    if (at == rows->rowCount()) {
      rows->insertRow(at);
    }
    auto* name = new QTableWidgetItem(rowName(word, options));
    name->setData(Qt::UserRole, word);
    name->setFlags(name->flags() & ~Qt::ItemIsEditable);
    rows->setItem(at, 0, name);
    int column = 1;
    for (const char* key : {"spindle_rpm", "feed", "plunge_feed"}) {
      const double value = row.value(QLatin1String(key)).toDouble();
      auto* cell = new QTableWidgetItem(cellText(column, value));
      cell->setData(Qt::UserRole, value);
      rows->setItem(at, column++, cell);
    }
  };
  const auto setRows = [rows, setRow](const QJsonArray& list) {
    rows->setRowCount(0);
    for (const QJsonValue& value : list) {
      setRow(value.toObject());
    }
  };
  setRows(tool.value(QStringLiteral("cutting_data")).toArray());
  for (const QJsonValue& value : tool.value(QStringLiteral("design_cutting_data")).toArray()) {
    QJsonObject row = value.toObject();
    row.insert(QStringLiteral("material"), kDesignRow + text(row, "material"));
    setRow(row);
  }
  QObject::connect(removeRow, &QPushButton::clicked, &dialog, [rows] {
    if (rows->currentRow() >= 0) {
      rows->removeRow(rows->currentRow());
    }
  });
  const int cuttingTab = tabs->addTab(cuttingPage, tr("Cutting Data"));

  // Info.
  auto* infoPage = new QWidget;
  auto* info = new QFormLayout(infoPage);
  auto* material = new QComboBox;
  material->setObjectName(QStringLiteral("camToolMaterial"));
  material->addItem(tr("Not given"), QString());
  material->addItem(tr("HSS"), QStringLiteral("hss"));
  material->addItem(tr("Cobalt"), QStringLiteral("cobalt"));
  material->addItem(tr("Carbide"), QStringLiteral("carbide"));
  material->addItem(tr("Insert"), QStringLiteral("insert"));
  auto* vendor = edit("camToolVendor");
  auto* part = edit("camToolPart");
  auto* notes = edit("camToolNotes");
  info->addRow(tr("Tool Material"), material);
  info->addRow(tr("Vendor"), vendor);
  info->addRow(tr("Part Number"), part);
  info->addRow(tr("Notes"), notes);
  tabs->addTab(infoPage, tr("Info"));

  // The key of the chosen kind's fields: a router bit's by its profile.
  const auto fieldsKey = [&] {
    const QString now = kind->currentData().toString();
    return now == QStringLiteral("router") ? QStringLiteral("router:") + routerProfile->currentData().toString() : now;
  };

  // Whether the tool cuts in a bore: a boring bar, or a grooving or
  // threading tool ticked so.
  auto* insideTick = qobject_cast<QCheckBox*>(kindWidgets[QStringLiteral("inside")]);
  const auto cutsInBore = [&] {
    const QString now = kind->currentData().toString();
    return now == QStringLiteral("boring") ||
           ((now == QStringLiteral("grooving") || now == QStringLiteral("threading")) && insideTick->isChecked());
  };

  // Shows the rows and tabs of the kind chosen, with its defaults greyed.
  const auto showKind = [&] {
    const QString now = kind->currentData().toString();
    const bool latheTool = latheKinds().contains(now);
    const bool router = now == QStringLiteral("router");
    const bool insert = now == QStringLiteral("turning") || now == QStringLiteral("boring");
    const auto found = kindFields().find(fieldsKey());
    for (auto& [key, w] : kindWidgets) {
      bool shown = false;
      if (found != kindFields().end()) {
        for (const KindField& f : found->second) {
          if (key == QLatin1String(f.key)) {
            shown = true;
            kindLabels[key]->setText(CamMachinesDialog::tr(f.label));
            if (auto* line = qobject_cast<QLineEdit*>(w)) {
              line->setPlaceholderText(f.required ? tr("Needed") : placeholderText(f, unit));
            }
          }
        }
      }
      cutter->setRowVisible(w, shown);
    }
    cutter->setRowVisible(minBore, cutsInBore());
    const bool coded = latheTool && !insert;
    cutter->setRowVisible(code, coded);
    cutter->setRowVisible(codeSaid, coded && !codeSaid->text().isEmpty());
    cutter->setRowVisible(routerProfile, router);
    cutter->setRowVisible(diameter, !(router && routerOwnDiameter(routerProfile->currentData().toString())));
    cutter->setRowVisible(flutes, !latheTool && now != QStringLiteral("probe"));
    if (latheTool) {
      diameterLabel->setText(now == QStringLiteral("boring") ? tr("Bar Diameter") : tr("Holder Size"));
      diameter->setToolTip(now == QStringLiteral("boring") ? tr("The bar's diameter: it must fit the stock's bore")
                                                           : tr("The holder's size, for the tool's default name"));
      fluteLabel->setText(tr("Depth of Cut"));
      fluteLength->setPlaceholderText(tr("Empty: %1, grooving %2, parting %3")
                                          .arg(lengthToRead(4.0, unit), lengthToRead(5.0, unit),
                                               lengthToRead(25.0, unit)));
      fluteLength->setToolTip(tr("The deepest cut in one pass"));
      stickOutLabel->setText(tr("Overhang"));
      stickOut->setPlaceholderText(tr("Empty: the depth of cut and %1").arg(lengthToRead(5.0, unit)));
      stickOut->setToolTip(tr("How far the tool reaches out of the turret"));
    } else {
      diameterLabel->setText(tr("Diameter"));
      diameter->setToolTip(tr("The cutting diameter; a tapered mill's at the top of its flutes"));
      fluteLabel->setText(router ? tr("Cutting Length") : tr("Flute Length"));
      fluteLength->setPlaceholderText(router ? tr("Empty: the profile's height") : tr("Empty: 3 × the diameter"));
      fluteLength->setToolTip(tr("The deepest cut in one pass"));
      stickOutLabel->setText(tr("Stick-Out"));
      stickOut->setPlaceholderText(tr("Empty: the flute length and %1").arg(lengthToRead(10.0, unit)));
      stickOut->setToolTip(tr("How far the tool reaches out of its holder"));
    }
    holderForm->setRowVisible(holderRow, !latheTool);
    holderForm->setRowVisible(holderNote, !latheTool);
    tabs->setTabVisible(insertTab, insert);
    tabs->setTabVisible(shaftTab, !latheTool);
    tabs->setTabVisible(cuttingTab, !latheTool);
    pictures->setCurrentIndex(latheTool ? 1 : 0);
    insertPicture->setCoded(insert);
    offsetLabel->setVisible(lathe && latheTool);
    offset->setVisible(lathe && latheTool);
    mountLabel->setVisible(lathe && options.mills && !latheTool);
    mount->setVisible(lathe && options.mills && !latheTool);
  };

  // The numbers loaded into fields as stored: a field left as shown sends
  // the stored number back exactly (59.99999999999999 degrees, shown as 60,
  // stays as it was).
  std::map<const QLineEdit*, std::pair<QString, QJsonValue>> loaded;
  const auto show = [&loaded](QLineEdit* line, const QString& shown, const QJsonValue& value) {
    line->setText(shown);
    if (value.isDouble() && !shown.isEmpty()) {
      loaded[line] = {shown, value};
    } else {
      loaded.erase(line);
    }
  };
  const auto sent = [&loaded](const QLineEdit* line) -> QJsonValue {
    const QString typed = line->text().trimmed();
    const auto it = loaded.find(line);
    if (it != loaded.end() && it->second.first == typed) {
      return it->second.second;
    }
    return typed;
  };

  // A field filled from a tool's value (as stored): the tool's at the
  // start, the library tool's for Library Value.
  const auto fill = [&](const QString& field, const QJsonValue& value) {
    if (field == QStringLiteral("name")) {
      name->setText(value.toString());
    } else if (field == QStringLiteral("shape")) {
      const QJsonObject shape = value.toObject();
      const QString k = text(shape, "kind");
      kind->setCurrentIndex(std::max(0, kind->findData(k)));
      // A router bit's values are its `bit`'s.
      const QJsonObject values = k == QStringLiteral("router") ? shape.value(QStringLiteral("bit")).toObject() : shape;
      if (k == QStringLiteral("router")) {
        routerProfile->setCurrentIndex(std::max(0, routerProfile->findData(text(values, "profile"))));
      }
      for (auto& [key, w] : kindWidgets) {
        const QJsonValue v = values.value(key);
        if (auto* box = qobject_cast<QCheckBox*>(w)) {
          box->setChecked(v.toBool());
        } else if (auto* combo = qobject_cast<QComboBox*>(w)) {
          combo->setCurrentIndex(std::max(0, combo->findData(v.toString(QStringLiteral("flat")))));
        } else if (auto* line = qobject_cast<QLineEdit*>(w)) {
          // A router bit's unused values are kept as zeros: shown empty.
          const bool unused = k == QStringLiteral("router") && key != QStringLiteral("tip_diameter") &&
                              v.isDouble() && v.toDouble() == 0.0;
          const bool angle = key.contains(QStringLiteral("angle"));
          show(line, v.isUndefined() || v.isNull() || unused ? QString() : (angle ? numberText(v) : lengthText(v)), v);
        }
      }
      showKind();
    } else if (field == QStringLiteral("diameter")) {
      show(diameter, value.isUndefined() ? QString() : lengthText(value), value);
    } else if (field == QStringLiteral("shank_diameter")) {
      show(shank, value.isUndefined() ? QString() : lengthText(value), value);
    } else if (field == QStringLiteral("flute_length")) {
      show(fluteLength, value.isUndefined() ? QString() : lengthText(value), value);
    } else if (field == QStringLiteral("length")) {
      show(stickOut, value.isUndefined() ? QString() : lengthText(value), value);
    } else if (field == QStringLiteral("flutes")) {
      flutes->setValue(value.toInt(2));
    } else if (field == QStringLiteral("neck")) {
      const QJsonObject neck = value.toObject();
      hasNeck->setChecked(!neck.isEmpty());
      show(neckDiameter, neck.isEmpty() ? QString() : lengthText(neck.value(QStringLiteral("diameter"))),
           neck.value(QStringLiteral("diameter")));
      show(neckLength, neck.isEmpty() ? QString() : lengthText(neck.value(QStringLiteral("length"))),
           neck.value(QStringLiteral("length")));
    } else if (field == QStringLiteral("tool_material")) {
      material->setCurrentIndex(std::max(0, material->findData(value.toString())));
    } else if (field == QStringLiteral("catalog")) {
      const QJsonObject catalog = value.toObject();
      vendor->setText(text(catalog, "vendor"));
      part->setText(text(catalog, "part_number"));
      code->setText(part->text());
      notes->setText(text(catalog, "notes"));
    } else if (field == QStringLiteral("holder")) {
      holder->setText(value.toString());
    } else if (field == QStringLiteral("insert")) {
      // The codes, and what was typed over them.
      const QJsonObject kept = value.toObject();
      const QJsonObject typed = kept.value(QStringLiteral("typed")).toObject();
      insertCode->setText(text(kept, "insert"));
      holderCode->setText(text(kept, "holder"));
      show(tipAngle, numberText(typed.value(QStringLiteral("tip_angle"))), typed.value(QStringLiteral("tip_angle")));
      show(approachAngle, numberText(typed.value(QStringLiteral("approach_angle"))),
           typed.value(QStringLiteral("approach_angle")));
      hand->setCurrentIndex(std::max(0, hand->findData(text(typed, "hand"))));
      if (auto* line = qobject_cast<QLineEdit*>(kindWidgets[QStringLiteral("nose_radius")]);
          line != nullptr && !text(kept, "insert").isEmpty() && !typed.contains(QStringLiteral("nose_radius"))) {
        line->clear();
      }
    } else if (field == QStringLiteral("min_bore")) {
      show(minBore, value.isUndefined() ? QString() : lengthText(value), value);
    } else if (field == QStringLiteral("cutting_data")) {
      setRows(value.toArray());
    } else if (field == QStringLiteral("cutting")) {
      const QJsonObject cutting = value.toObject();
      // Feeds a length per minute, with the unit (a bare number would be
      // the design's unit).
      show(rpm, cutting.isEmpty() ? QString() : numberText(cutting.value(QStringLiteral("spindle_rpm"))),
           cutting.value(QStringLiteral("spindle_rpm")));
      show(feed, cutting.isEmpty() ? QString() : lengthText(cutting.value(QStringLiteral("feed"))),
           cutting.value(QStringLiteral("feed")));
      show(plunge, cutting.isEmpty() ? QString() : lengthText(cutting.value(QStringLiteral("plunge_feed"))),
           cutting.value(QStringLiteral("plunge_feed")));
    }
  };
  static const QStringList fields = {QStringLiteral("shape"),  QStringLiteral("name"),           QStringLiteral("diameter"),
                                     QStringLiteral("flute_length"), QStringLiteral("flutes"),   QStringLiteral("shank_diameter"),
                                     QStringLiteral("neck"),   QStringLiteral("holder"),         QStringLiteral("length"),
                                     QStringLiteral("cutting"), QStringLiteral("tool_material"), QStringLiteral("catalog"),
                                     QStringLiteral("cutting_data"), QStringLiteral("insert"),
                                     QStringLiteral("min_bore")};
  // The nose radius: a new tool's 0.4 mm until it is edited (an insert code
  // typed meanwhile takes its place with the code's radius); a tool whose
  // radius is its insert code's shows the field empty.
  const QString defaultNose = lengthText(0.4);
  auto* nose = qobject_cast<QLineEdit*>(kindWidgets[QStringLiteral("nose_radius")]);
  auto noseDefault = std::make_shared<bool>(tool.isEmpty());
  if (tool.isEmpty()) {
    showKind();
    const double size = lathe ? 20.0 : 6.0;
    show(diameter, lengthText(size), size);
    show(nose, defaultNose, 0.4);
    // A grooving or parting insert's usual width.
    show(qobject_cast<QLineEdit*>(kindWidgets[QStringLiteral("width")]), lengthText(3.0), 3.0);
  } else {
    for (const QString& field : fields) {
      fill(field, tool.value(field));
    }
  }
  QObject::connect(nose, &QLineEdit::textEdited, &dialog, [noseDefault] { *noseDefault = false; });
  // Whether the width is ours, a new tool's 3 mm or an earlier code's: a
  // code that does not say it leaves the field empty then.
  auto* insertWidth = qobject_cast<QLineEdit*>(kindWidgets[QStringLiteral("width")]);
  auto widthOurs = std::make_shared<bool>(tool.isEmpty());
  QObject::connect(insertWidth, &QLineEdit::textEdited, &dialog, [widthOurs] { *widthOurs = false; });

  // The code typed: its values into the fields, those it does not say left
  // as they are.
  const auto fillFromCode = [&] {
    part->setText(code->text());
    QStringList said;
    const QString typed = code->text().trimmed();
    if (!typed.isEmpty() && options.query) {
      QJsonObject read;
      try {
        read = options.query({{QStringLiteral("query"), QStringLiteral("cam_lathe_code")}, {QStringLiteral("code"), typed}})
                   .toObject()
                   .value(QStringLiteral("code"))
                   .toObject();
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("CAM tool editor: cam_lathe_code: %1")
                                    .arg(logname::text(QString::fromUtf8(e.what())));
      }
      if (const int at = kind->findData(text(read, "kind")); at >= 0) {
        kind->setCurrentIndex(at);
        said << shapeName(text(read, "kind"));
      }
      const auto put = [&](const char* key, QLineEdit* line, const QString& label) {
        if (const QJsonValue v = read.value(QLatin1String(key)); v.isDouble()) {
          const QString shown = QLatin1String(key) == QLatin1String("angle") ? numberText(v) : lengthText(v);
          show(line, shown, v);
          said << QStringLiteral("%1 %2").arg(label.toLower(), shown);
        }
      };
      const auto field = [&](const char* key) { return qobject_cast<QLineEdit*>(kindWidgets[QString::fromLatin1(key)]); };
      const QString readKind = text(read, "kind");
      if (read.contains(QStringLiteral("width"))) {
        put("width", insertWidth, tr("Width"));
        *widthOurs = true;
      } else if (readKind == QStringLiteral("grooving") || readKind == QStringLiteral("parting")) {
        if (*widthOurs) {
          show(insertWidth, QString(), QJsonValue());
        }
        said << tr("measure the insert's width");
      }
      put("nose_radius", field("nose_radius"), tr("Nose Radius"));
      put("angle", field("angle"), tr("Thread Angle"));
      put("size", diameter, tr("Holder Size"));
      if (read.contains(QStringLiteral("inside"))) {
        insideTick->setChecked(read.value(QStringLiteral("inside")).toBool());
        said << (insideTick->isChecked() ? tr("cuts in a bore") : tr("cuts outside"));
      }
      put("min_bore", minBore, tr("Smallest Bore"));
      if (read.value(QStringLiteral("full_profile")).toBool()) {
        field("tip_radius")->clear();
        said << (read.contains(QStringLiteral("pitch"))
                     ? tr("full profile for a pitch of %1").arg(lengthText(QJsonValue(
                           std::round(numberOf(read, "pitch") * 1000.0) / 1000.0)))
                     : tr("full profile"));
      } else if (read.contains(QStringLiteral("full_profile"))) {
        // Without one it would count as a full profile and cut too shallow.
        said << tr("partial profile: give its tip radius");
      }
      const QString side = text(read, "hand");
      if (!side.isEmpty()) {
        said << (side == QStringLiteral("left") ? tr("left hand") : tr("right hand"));
      }
      codeSaid->setText(said.isEmpty() ? tr("MitCad does not know this code: fill in the values below.")
                                       : tr("From the code: %1.").arg(said.join(QStringLiteral(", "))));
      qInfo().noquote() << QStringLiteral("CAM tool editor: code %1: %2")
                               .arg(typed, said.isEmpty() ? QStringLiteral("not read") : said.join(QStringLiteral(", ")));
    } else {
      codeSaid->clear();
    }
    showKind();
  };
  QObject::connect(code, &QLineEdit::textEdited, &dialog, fillFromCode);
  QObject::connect(part, &QLineEdit::textEdited, &dialog, [code](const QString& typed) { code->setText(typed); });

  // The insert and holder as `cam_tool_put` takes them: what is typed only;
  // an angle that is a plain number as a number (degrees).
  const auto insertOut = [&] {
    QJsonObject out;
    for (const auto& [key, e] : {std::pair<const char*, QLineEdit*>{"insert", insertCode},
                                 std::pair<const char*, QLineEdit*>{"holder", holderCode}}) {
      if (!e->text().trimmed().isEmpty()) {
        out.insert(QLatin1String(key), e->text().trimmed());
      }
    }
    for (const auto& [key, e] : {std::pair<const char*, QLineEdit*>{"tip_angle", tipAngle},
                                 std::pair<const char*, QLineEdit*>{"approach_angle", approachAngle}}) {
      const QString typed = e->text().trimmed();
      if (!typed.isEmpty()) {
        bool ok = false;
        const double degrees = typed.toDouble(&ok);
        const QJsonValue kept = sent(e);
        out.insert(QLatin1String(key), kept.isDouble() ? kept : ok ? QJsonValue(degrees) : QJsonValue(typed));
      }
    }
    if (!hand->currentData().toString().isEmpty()) {
      out.insert(QStringLiteral("hand"), hand->currentData().toString());
    }
    return out;
  };

  // The tool as `cam_tool_put` takes it; `why` said when it cannot be (a
  // missing value).
  QString why;
  const auto build = [&]() -> QJsonObject {
    why.clear();
    const QString now = kind->currentData().toString();
    const bool latheTool = latheKinds().contains(now);
    const bool router = now == QStringLiteral("router");
    const QString profile = routerProfile->currentData().toString();
    QJsonObject shape{{QStringLiteral("kind"), now}};
    if (keptKind && now == storedKind) {
      shape = storedShape;
    }
    if (router) {
      shape.insert(QStringLiteral("profile"), profile);
      if (profile == text(storedBit, "profile") && storedBit.contains(QStringLiteral("bearing"))) {
        shape.insert(QStringLiteral("bearing"), storedBit.value(QStringLiteral("bearing")));
      }
      if (profile == QStringLiteral("custom")) {
        shape.insert(QStringLiteral("points"), storedBit.value(QStringLiteral("points")));
      }
    }
    const auto found = kindFields().find(fieldsKey());
    if (found != kindFields().end()) {
      for (const KindField& f : found->second) {
        QWidget* w = kindWidgets[QString::fromLatin1(f.key)];
        if (auto* box = qobject_cast<QCheckBox*>(w)) {
          if (box->isChecked()) {
            shape.insert(QLatin1String(f.key), true);
          }
        } else if (auto* combo = qobject_cast<QComboBox*>(w)) {
          shape.insert(QLatin1String(f.key), combo->currentData().toString());
        } else if (auto* line = qobject_cast<QLineEdit*>(w)) {
          const QString typed = line->text().trimmed();
          if (!typed.isEmpty()) {
            shape.insert(QLatin1String(f.key), sent(line));
          } else if (f.required) {
            why = tr("Give the %1.").arg(CamMachinesDialog::tr(f.label).toLower());
          }
        }
      }
    }
    const bool ownDiameter = router && routerOwnDiameter(profile);
    QJsonObject out{{QStringLiteral("number"), options.numbered ? number->value() : 1},
                    {QStringLiteral("shape"), shape},
                    {QStringLiteral("diameter"), ownDiameter ? QJsonValue(QStringLiteral("0")) : sent(diameter)}};
    if (!ownDiameter && diameter->text().trimmed().isEmpty()) {
      why = !latheTool                         ? tr("Give the diameter.")
            : now == QStringLiteral("boring") ? tr("Give the bar's diameter.")
                                              : tr("Give the holder's size.");
    }
    if (now != QStringLiteral("probe")) {
      out.insert(QStringLiteral("flutes"), flutes->value());
    }
    const auto put = [&out, &sent](const char* key, const QLineEdit* e) {
      if (!e->text().trimmed().isEmpty()) {
        out.insert(QLatin1String(key), sent(e));
      }
    };
    put("name", name);
    put("flute_length", fluteLength);
    put("shank_diameter", shank);
    put("length", stickOut);
    put("holder", holder);
    if (cutsInBore()) {
      put("min_bore", minBore);
    }
    if (hasNeck->isChecked()) {
      if (neckDiameter->text().trimmed().isEmpty() || neckLength->text().trimmed().isEmpty()) {
        why = tr("Give the neck's diameter and length, or no neck.");
      }
      out.insert(QStringLiteral("neck"), QJsonObject{{QStringLiteral("diameter"), sent(neckDiameter)},
                                                     {QStringLiteral("length"), sent(neckLength)}});
    }
    const int cuttingGiven = (rpm->text().trimmed().isEmpty() ? 0 : 1) + (feed->text().trimmed().isEmpty() ? 0 : 1) +
                             (plunge->text().trimmed().isEmpty() ? 0 : 1);
    if (cuttingGiven == 3) {
      bool ok = false;
      const double speed = rpm->text().trimmed().toDouble(&ok);
      const QJsonValue speedSent = sent(rpm);
      out.insert(QStringLiteral("cutting"),
                 QJsonObject{{QStringLiteral("spindle_rpm"), speedSent.isDouble() ? speedSent
                                                             : ok             ? QJsonValue(speed)
                                                                              : QJsonValue(rpm->text().trimmed())},
                             {QStringLiteral("feed"), sent(feed)},
                             {QStringLiteral("plunge_feed"), sent(plunge)}});
    } else if (cuttingGiven > 0) {
      why = tr("Give the spindle speed, the feed and the plunge feed, or none of them.");
    }
    // The rows always go with the tool, so that every way it is saved
    // (a renumber, a library put) keeps them.
    if (!latheTool) {
      QJsonArray list;
      QJsonArray design;
      for (int i = 0; i < rows->rowCount(); ++i) {
        const QString key = rows->item(i, 0)->data(Qt::UserRole).toString();
        const bool designs = key.startsWith(kDesignRow);
        QJsonObject row{{QStringLiteral("material"), designs ? key.mid(kDesignRow.size()) : key}};
        int column = 1;
        for (const char* key : {"spindle_rpm", "feed", "plunge_feed"}) {
          bool ok = false;
          const QTableWidgetItem* cell = rows->item(i, column);
          const QString typed = cell ? cell->text().trimmed() : QString();
          double v = typed.toDouble(&ok);
          if (!ok) {
            why = tr("Give each stock material's spindle speed, feed and plunge feed as numbers.");
          } else if (const QVariant kept = cell->data(Qt::UserRole);
                     kept.isValid() && cellText(column, kept.toDouble()) == typed) {
            v = kept.toDouble();
          } else if (column > 1) {
            v *= lengthUnitSize(unit); // the row is kept in mm/min
          }
          ++column;
          row.insert(QLatin1String(key), v);
        }
        (designs ? design : list).append(row);
      }
      out.insert(QStringLiteral("cutting_data"), list);
      // Only a design's tool has these: a library's never gets them.
      if (!design.isEmpty() || tool.contains(QStringLiteral("design_cutting_data"))) {
        out.insert(QStringLiteral("design_cutting_data"), design);
      }
    } else if (tool.contains(QStringLiteral("cutting_data"))) {
      out.insert(QStringLiteral("cutting_data"), tool.value(QStringLiteral("cutting_data")));
    }
    if (!material->currentData().toString().isEmpty()) {
      out.insert(QStringLiteral("tool_material"), material->currentData().toString());
    }
    QJsonObject catalog;
    for (const auto& [key, e] : {std::pair<const char*, QLineEdit*>{"vendor", vendor},
                                 std::pair<const char*, QLineEdit*>{"part_number", part},
                                 std::pair<const char*, QLineEdit*>{"notes", notes}}) {
      if (!e->text().trimmed().isEmpty()) {
        catalog.insert(QLatin1String(key), e->text().trimmed());
      }
    }
    if (!catalog.isEmpty()) {
      out.insert(QStringLiteral("catalog"), catalog);
    }
    if (lathe && options.mills && !latheTool) {
      // A live tool and its holder on the turret.
      out.insert(QStringLiteral("mount"), mount->currentData().toString());
    } else if (!lathe && tool.contains(QStringLiteral("mount"))) {
      out.insert(QStringLiteral("mount"), tool.value(QStringLiteral("mount")));
    }
    if (latheTool && options.numbered && offset->value() > 0) {
      out.insert(QStringLiteral("offset"), offset->value());
    } else if (latheTool && !options.numbered && tool.contains(QStringLiteral("offset"))) {
      out.insert(QStringLiteral("offset"), tool.value(QStringLiteral("offset")));
    }
    if (now == QStringLiteral("turning") || now == QStringLiteral("boring")) {
      const QJsonObject inserted = insertOut();
      if (!inserted.isEmpty()) {
        out.insert(QStringLiteral("insert"), inserted);
      }
    }
    return out;
  };

  // The tool as the model would keep it, or why it is refused.
  const auto check = [&](const QJsonObject& built, QString* refusal) -> QJsonObject {
    if (!why.isEmpty()) {
      *refusal = why;
      return {};
    }
    if (!options.query) {
      return {};
    }
    try {
      return options.query({{QStringLiteral("query"), QStringLiteral("cam_tool_shape")}, {QStringLiteral("tool"), built}})
          .toObject();
    } catch (const std::exception& e) {
      *refusal = cam::camMessage(userText(QString::fromUtf8(e.what())), unit);
      return {};
    }
  };
  // The pictures, the back angle and the codes' values as placeholders, as
  // the fields change.
  // A stored turning tool's insert angles and hand that its codes do not
  // give (an older file, a tool put by a script) are shown as typed, so
  // that saving keeps them.
  if (!insertJson.isEmpty() && (storedKind == QStringLiteral("turning") || storedKind == QStringLiteral("boring"))) {
    QString refusal;
    const QJsonObject fromCodes = check(build(), &refusal).value(QStringLiteral("tool")).toObject()
                                      .value(QStringLiteral("insert")).toObject();
    if (refusal.isEmpty()) {
      for (const auto& [key, e] : {std::pair<const char*, QLineEdit*>{"tip_angle", tipAngle},
                                   std::pair<const char*, QLineEdit*>{"approach_angle", approachAngle}}) {
        const QJsonValue stored = insertJson.value(QLatin1String(key));
        if (stored.isDouble() && e->text().trimmed().isEmpty() &&
            std::abs(numberOf(fromCodes, key) - stored.toDouble()) > 1e-9) {
          show(e, numberText(stored), stored);
        }
      }
      if (!text(insertJson, "hand").isEmpty() && hand->currentIndex() == 0 &&
          text(fromCodes, "hand") != text(insertJson, "hand")) {
        hand->setCurrentIndex(std::max(0, hand->findData(text(insertJson, "hand"))));
      }
      qInfo().noquote() << QStringLiteral("CAM tool editor: insert values kept as typed: %1 %2 %3")
                               .arg(tipAngle->text(), approachAngle->text(), hand->currentData().toString());
    }
  }
  auto* redraw = new QTimer(&dialog);
  redraw->setSingleShot(true);
  redraw->setInterval(250);
  QObject::connect(redraw, &QTimer::timeout, &dialog, [&, redraw] {
    if (modelHeldFor(&dialog)) {
      redraw->start(); // the tool's shape is the model's answer (mitcad#6114)
      return;
    }
    const QString now = kind->currentData().toString();
    const bool insert = now == QStringLiteral("turning") || now == QStringLiteral("boring");
    if (insert && *noseDefault) {
      const QSignalBlocker blocker(nose);
      const bool hasCode = !insertCode->text().trimmed().isEmpty();
      if (hasCode && nose->text().trimmed() == defaultNose) {
        nose->clear();
      } else if (!hasCode && nose->text().trimmed().isEmpty()) {
        nose->setText(defaultNose);
      }
    }
    QString refusal;
    const QJsonObject shaped = check(build(), &refusal);
    QList<QPointF> profile;
    for (const QJsonValue& point : shaped.value(QStringLiteral("profile")).toArray()) {
      profile << QPointF(point.toArray().at(0).toDouble(), point.toArray().at(1).toDouble());
    }
    picture->setProfile(profile, numberOf(shaped.value(QStringLiteral("tool")).toObject(), "flute_length"));
    // The holder of the holder library above it, and what is said of it.
    QList<QPointF> holderProfile;
    const QJsonObject toolHolder = shaped.value(QStringLiteral("tool_holder")).toObject();
    for (const QJsonValue& point : toolHolder.value(QStringLiteral("profile")).toArray()) {
      holderProfile << QPointF(point.toArray().at(0).toDouble(), point.toArray().at(1).toDouble());
    }
    picture->setHolder(holderProfile, numberOf(shaped.value(QStringLiteral("tool")).toObject(), "length"));
    holderNote->setText(cam::camMessage(userText(shaped.value(QStringLiteral("holder_note")).toString()), unit));
    insertPicture->setOutline(shaped.value(QStringLiteral("outline")).toObject());
    const QJsonObject kept = shaped.value(QStringLiteral("tool")).toObject().value(QStringLiteral("insert")).toObject();
    tipAngle->setPlaceholderText(kept.contains(QStringLiteral("tip_angle")) ? plain(numberOf(kept, "tip_angle")) : QString());
    approachAngle->setPlaceholderText(
        kept.contains(QStringLiteral("approach_angle")) ? plain(numberOf(kept, "approach_angle")) : QString());
    const QJsonObject code = shaped.value(QStringLiteral("insert")).toObject();
    if (insert) {
      nose->setPlaceholderText(code.isEmpty() ? lengthToRead(0.0, unit)
                                              : tr("%1 from the insert code")
                                                    .arg(lengthToRead(numberOf(code, "nose_radius"), unit)));
    }
    backAngle->setText(shaped.contains(QStringLiteral("back_angle"))
                           ? tr("%1°").arg(plain(numberOf(shaped, "back_angle")))
                           : tr("Type an insert code, a holder code or the angles"));
    message->setText(refusal);
  });
  const auto changed = [redraw] { redraw->start(); };
  for (QLineEdit* line : dialog.findChildren<QLineEdit*>()) {
    QObject::connect(line, &QLineEdit::textChanged, &dialog, changed);
  }
  for (QComboBox* combo : dialog.findChildren<QComboBox*>()) {
    QObject::connect(combo, &QComboBox::currentIndexChanged, &dialog, changed);
  }
  for (QCheckBox* box : dialog.findChildren<QCheckBox*>()) {
    QObject::connect(box, &QCheckBox::toggled, &dialog, changed);
  }
  QObject::connect(flutes, &QSpinBox::valueChanged, &dialog, changed);
  QObject::connect(kind, &QComboBox::currentIndexChanged, &dialog, showKind);
  QObject::connect(insideTick, &QCheckBox::toggled, &dialog, showKind);
  QObject::connect(routerProfile, &QComboBox::currentIndexChanged, &dialog, showKind);
  QObject::connect(hasNeck, &QCheckBox::toggled, &dialog, [&](bool on) {
    neckDiameter->setEnabled(on);
    neckLength->setEnabled(on);
  });
  neckDiameter->setEnabled(hasNeck->isChecked());
  neckLength->setEnabled(hasNeck->isChecked());
  QObject::connect(useCodes, &QPushButton::clicked, &dialog, [&] {
    tipAngle->clear();
    approachAngle->clear();
    hand->setCurrentIndex(0);
    if (!insertCode->text().trimmed().isEmpty()) {
      nose->clear();
    }
    changed();
  });

  // The calculator works for the tool as it is now in the fields.
  QObject::connect(calculate, &QPushButton::clicked, &dialog, [&] {
    QJsonObject built = build();
    if (!why.isEmpty()) {
      message->setText(why);
      return;
    }
    built.remove(QStringLiteral("cutting_data"));
    built.remove(QStringLiteral("design_cutting_data"));
    if (const std::optional<QJsonObject> row = calculateCamToolRow(&dialog, built, options)) {
      setRow(*row);
      qInfo().noquote() << QStringLiteral("CAM tool editor: row for %1 set").arg(row->value(QStringLiteral("material")).toString());
    }
  });
  QObject::connect(rows, &QTableWidget::itemChanged, &dialog, changed);

  // Own values: said at the top, and the library's put back from the menu.
  const auto ownLabelOf = [](const QString& field) {
    static const std::map<QString, const char*> labels = {
        {QStringLiteral("name"), TRN("Name")},
        {QStringLiteral("shape"), TRN("Kind and its values")},
        {QStringLiteral("diameter"), TRN("Diameter")},
        {QStringLiteral("min_bore"), TRN("Smallest Bore")},
        {QStringLiteral("shank_diameter"), TRN("Shank Diameter")},
        {QStringLiteral("flute_length"), TRN("Flute Length")},
        {QStringLiteral("flutes"), TRN("Flutes")},
        {QStringLiteral("neck"), TRN("Neck")},
        {QStringLiteral("tool_material"), TRN("Tool Material")},
        {QStringLiteral("catalog"), TRN("Vendor and Part Number")},
        {QStringLiteral("holder"), TRN("Holder")},
        {QStringLiteral("length"), TRN("Stick-Out")},
        {QStringLiteral("cutting"), TRN("Cutting Data")},
        {QStringLiteral("cutting_data"), TRN("Speeds per Cutting Group")},
        {QStringLiteral("insert"), TRN("Insert")}};
    const auto it = labels.find(field);
    return it == labels.end() ? field : CamMachinesDialog::tr(it->second);
  };
  QStringList ownNames;
  for (const QString& field : options.own) {
    ownNames << ownLabelOf(field);
    if (!options.libraryTool.isEmpty() && fields.contains(field)) {
      libraryMenu->addAction(ownLabelOf(field), &dialog, [&fill, &options, field, &changed] {
        fill(field, options.libraryTool.value(field));
        qInfo().noquote() << QStringLiteral("CAM tool editor: library value for %1").arg(field);
        changed();
      });
    }
  }
  ownLabel->setText(ownNames.isEmpty()
                        ? QString()
                        : tr("Its own values, kept when the crib is updated from its library: %1.")
                              .arg(ownNames.join(QStringLiteral(", "))));
  ownLabel->setVisible(!ownNames.isEmpty());
  libraryValue->setVisible(!ownNames.isEmpty() && !options.libraryTool.isEmpty());

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  layout->addWidget(buttons);
  QJsonObject result;
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
    if (options.numbered && options.taken.contains(number->value())) {
      message->setText(tr("Another tool has the number %1.").arg(number->value()));
      return;
    }
    const QJsonObject built = build();
    QString refusal;
    check(built, &refusal);
    if (!refusal.isEmpty()) {
      message->setText(refusal);
      qInfo().noquote() << QStringLiteral("CAM tool editor refused: %1").arg(logname::text(withPlainSpaces(refusal)));
      return;
    }
    result = built;
    dialog.accept();
  });
  changed();
  qInfo().noquote() << QStringLiteral("CAM tool editor opened: %1 %2").arg(options.title, kind->currentData().toString());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }
  return result;
}

#undef TRN

} // namespace mitcad
