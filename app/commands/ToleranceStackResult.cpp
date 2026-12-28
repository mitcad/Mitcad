// SPDX-License-Identifier: MIT
#include "ToleranceStackResult.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <initializer_list>
#include <optional>
#include <utility>
#include <vector>

#include <BRep_Builder.hxx>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QStringList>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../framework/ModelMessages.hpp"
#include "../view/MeasurementWire.hpp"

namespace mitcad {

namespace {

constexpr double kNoLength = 1e-6; // mm: an arrow this short is not drawn

QJsonObject objectAt(const QJsonObject& from, const char* key) { return from.value(QLatin1String(key)).toObject(); }

double numberAt(const QJsonObject& from, const char* key) { return from.value(QLatin1String(key)).toDouble(); }

QString textAt(const QJsonObject& from, const char* key) { return from.value(QLatin1String(key)).toString(); }

// A signed length as the panel shows it, never "-0 mm".
QString length(double millimetres, const LengthFormat& format) {
  return componentLengthInUnit(millimetres, format, 1e-4);
}

// The same with its sign, for deviations.
QString signedLength(double millimetres, const LengthFormat& format) {
  const QString shown = length(millimetres, format);
  return millimetres >= 1e-4 ? QStringLiteral("+%1").arg(shown) : shown;
}

// A length in mm for the log.
QString logged(double millimetres) {
  QString text = QString::number(millimetres, 'f', 4);
  while (text.endsWith(QLatin1Char('0'))) {
    text.chop(1);
  }
  if (text.endsWith(QLatin1Char('.'))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

// "±0.15 mm", or "+0.021 mm / 0 mm" for unequal deviations.
QString toleranceText(double upper, double lower, const LengthFormat& format) {
  if (std::abs(upper + lower) < 1e-9) {
    return QStringLiteral("±%1").arg(length(upper, format));
  }
  return QStringLiteral("%1 / %2").arg(signedLength(upper, format), signedLength(lower, format));
}

QString rangeText(const QJsonObject& gap, const LengthFormat& format) {
  return QObject::tr("%1 to %2", "the least and the largest gap")
      .arg(length(numberAt(gap, "minimum"), format), length(numberAt(gap, "maximum"), format));
}

// Whether the dimensions add up to the gap picked in the model; true
// without one.
bool addsUp(const QJsonObject& answer) {
  return objectAt(answer, "gap").value(QStringLiteral("adds_up")).toBool(true);
}

// Passed or not by a method, in one sentence for the tables; empty without
// a target.
QString verdict(const QJsonObject& gap, bool adds, const LengthFormat& format) {
  const QJsonValue passed = gap.value(QStringLiteral("passed"));
  if (!passed.isBool()) {
    return QString();
  }
  if (passed.toBool()) {
    return QObject::tr("Passes");
  }
  if (!adds) {
    return QObject::tr("Does not pass: the dimensions do not add up to the gap");
  }
  const double under = numberAt(gap, "under");
  const double over = numberAt(gap, "over");
  if (under > 0.0 && over > 0.0) {
    return QObject::tr("Does not pass: up to %1 too small and up to %2 too large")
        .arg(length(under, format), length(over, format));
  }
  return under > 0.0 ? QObject::tr("Does not pass: up to %1 too small").arg(length(under, format))
                     : QObject::tr("Does not pass: up to %1 too large").arg(length(over, format));
}

QString loggedVerdict(const QJsonObject& gap, bool adds) {
  const QJsonValue passed = gap.value(QStringLiteral("passed"));
  if (!passed.isBool()) {
    return QStringLiteral("no target");
  }
  if (passed.toBool()) {
    return QStringLiteral("passes");
  }
  return adds ? QStringLiteral("fails, under %1, over %2")
                    .arg(logged(numberAt(gap, "under")), logged(numberAt(gap, "over")))
              : QStringLiteral("fails, does not add up");
}

// Where a row's tolerance is from.
QString toleranceSource(const QJsonObject& row) {
  const QString from = textAt(row, "tolerance_from");
  if (from == QStringLiteral("row")) {
    return QObject::tr("Its own", "where a dimension's tolerance is from");
  }
  if (from == QStringLiteral("annotation")) {
    return QObject::tr("Annotation", "where a dimension's tolerance is from");
  }
  if (from == QStringLiteral("general")) {
    return QObject::tr("General tolerance", "where a dimension's tolerance is from");
  }
  return QObject::tr("None", "where a dimension's tolerance is from");
}

// The design's options the answer is for: the configuration's name, else
// each option with its value; empty in a design without options.
QString shownFor(const QJsonObject& answer) {
  const QJsonObject shown = objectAt(answer, "shown_for");
  const QString configuration = textAt(shown, "configuration");
  if (!configuration.isEmpty()) {
    return configuration;
  }
  QStringList options;
  for (const QJsonValue& value : shown.value(QStringLiteral("options")).toArray()) {
    const QJsonObject option = value.toObject();
    options << QStringLiteral("%1 %2").arg(textAt(option, "name"), textAt(option, "value"));
  }
  return options.join(QStringLiteral(", "));
}

// A name not in `taken` yet: a second one gets "(2)".
QString unique(const QString& name, QSet<QString>& taken) {
  QString own = name;
  for (int n = 2; taken.contains(own); ++n) {
    own = QStringLiteral("%1 (%2)").arg(name).arg(n);
  }
  taken.insert(own);
  return own;
}

std::vector<QJsonObject> rowsOf(const QJsonObject& answer) {
  std::vector<QJsonObject> rows;
  for (const QJsonValue& value : answer.value(QStringLiteral("rows")).toArray()) {
    rows.push_back(value.toObject());
  }
  return rows;
}

// ---------------------------------------------------------------------------
// The arrows

std::optional<gp_Pnt> pointOf(const QJsonValue& value) {
  const QJsonArray at = value.toArray();
  if (at.size() != 3) {
    return std::nullopt;
  }
  return gp_Pnt(at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble());
}

std::optional<std::array<gp_Pnt, 2>> endsOf(const QJsonValue& value) {
  const QJsonArray ends = value.toArray();
  const std::optional<gp_Pnt> from = pointOf(ends.at(0));
  const std::optional<gp_Pnt> to = pointOf(ends.at(1));
  if (!from || !to) {
    return std::nullopt;
  }
  return std::array<gp_Pnt, 2>{*from, *to};
}

// The arrows side by side along the stack's direction: the gap in the first
// lane, a row in each of the next.
class Lanes {
public:
  Lanes(const QJsonObject& answer, const std::vector<QJsonObject>& rows) {
    const std::optional<gp_Pnt> way = pointOf(answer.value(QStringLiteral("direction")));
    const gp_Vec along = way ? gp_Vec(way->XYZ()) : gp_Vec();
    if (along.Magnitude() < 0.5) {
      return; // no direction: nothing to draw along
    }
    m_side = gp_Vec(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(along)).XDirection());
    std::optional<double> least;
    std::optional<double> most;
    const auto take = [&along, &least, &most](const QJsonValue& value) {
      if (const auto ends = endsOf(value)) {
        for (const gp_Pnt& end : *ends) {
          const double at = gp_Vec(end.XYZ()).Dot(along);
          least = std::min(least.value_or(at), at);
          most = std::max(most.value_or(at), at);
        }
      }
    };
    for (const QJsonObject& row : rows) {
      take(row.value(QStringLiteral("arrow")));
    }
    take(answer.value(QStringLiteral("gap_arrow")));
    m_reach = least && most ? *most - *least : 0.0;
  }

  bool drawn() const { return m_reach > kNoLength; }

  gp_Pnt place(const gp_Pnt& point, int lane) const {
    return point.Translated(m_side * (static_cast<double>(lane) * m_reach * 0.05));
  }

  // A line with an arrowhead at its end; null for a dimension of no length.
  TopoDS_Shape arrow(const gp_Pnt& from, const gp_Pnt& to) const {
    const TopoDS_Edge line = measurementSegment(from, to);
    if (line.IsNull()) {
      return TopoDS_Shape();
    }
    TopoDS_Compound drawn;
    BRep_Builder builder;
    builder.MakeCompound(drawn);
    builder.Add(drawn, line);
    const gp_Vec run(from, to);
    const double head = std::min(m_reach * 0.03, run.Magnitude() * 0.5);
    const gp_Vec back = run.Normalized() * -head;
    for (const double side : {0.4, -0.4}) {
      const TopoDS_Edge barb = measurementSegment(to, to.Translated(back + m_side * (side * head)));
      if (!barb.IsNull()) {
        builder.Add(drawn, barb);
      }
    }
    return drawn;
  }

private:
  gp_Vec m_side;
  double m_reach = 0.0;
};

QJsonObject markerAt(const QString& label, const gp_Pnt& p, const gp_Pnt& q) {
  return {{QStringLiteral("label"), label},
          {QStringLiteral("at"), QJsonArray{(p.X() + q.X()) / 2.0, (p.Y() + q.Y()) / 2.0, (p.Z() + q.Z()) / 2.0}}};
}

// ---------------------------------------------------------------------------
// The panel's rows

void addValue(std::vector<Inspection::Value>& values, const QString& name, const QString& value,
              const QString& tip = QString()) {
  Inspection::Value row;
  row.name = name;
  row.value = value;
  row.tip = tip;
  values.push_back(std::move(row));
}

// Passed or not by a method, in words; nothing without a target. Why not is
// in rows of its own: the panel cuts a value wider than itself, as the whole
// sentence is at its default width.
void addVerdict(std::vector<Inspection::Value>& values, const QJsonObject& gap, bool adds,
                const LengthFormat& format) {
  const QJsonValue passed = gap.value(QStringLiteral("passed"));
  if (!passed.isBool()) {
    return;
  }
  addValue(values, QObject::tr("Result"), passed.toBool() ? QObject::tr("Passes") : QObject::tr("Does not pass"));
  if (passed.toBool()) {
    return;
  }
  if (!adds) {
    addValue(values, QObject::tr("Reason"), QObject::tr("Does not add up"),
             QObject::tr("The dimensions do not add up to the gap in the model"));
    return;
  }
  if (const double under = numberAt(gap, "under"); under > 0.0) {
    addValue(values, QObject::tr("Too small"), QObject::tr("up to %1", "a length").arg(length(under, format)),
             QObject::tr("How far the least gap is under the least gap allowed"));
  }
  if (const double over = numberAt(gap, "over"); over > 0.0) {
    addValue(values, QObject::tr("Too large"), QObject::tr("up to %1", "a length").arg(length(over, format)),
             QObject::tr("How far the largest gap is over the largest gap allowed"));
  }
}

// What the methods with a spread assume, read without a tooltip too.
void addAssumptions(std::vector<Inspection::Value>& values) {
  addValue(values, QObject::tr("Assumes"), QObject::tr("Independent dimensions"),
           QObject::tr("The size of one part says nothing about the size of another"));
  addValue(values, QObject::tr("Also assumes"), QObject::tr("Centered processes"),
           QObject::tr("The parts are on average in the middle of their tolerance"));
}

// A method's group: the gap, passed or not, and with a spread the share
// outside the target.
Inspection::Group methodGroup(const QString& title, const QJsonObject& gap, bool adds, const LengthFormat& format,
                              const QString& tip) {
  Inspection::Group group;
  group.title = title;
  addValue(group.values, QObject::tr("Gap"), rangeText(gap, format), tip);
  addVerdict(group.values, gap, adds, format);
  if (gap.contains(QStringLiteral("outside")) && gap.value(QStringLiteral("passed")).isBool()) {
    addValue(group.values, QObject::tr("Outside target"), stackPercent(numberAt(gap, "outside")),
             QObject::tr("The share of assemblies whose gap is not within the target"));
  }
  return group;
}

QJsonObject warning(const QString& message) {
  return {{QStringLiteral("level"), QStringLiteral("warning")}, {QStringLiteral("message"), message}};
}

QString simulatedTitle(const QJsonObject& simulated) {
  const int tries = simulated.value(QStringLiteral("tries")).toInt();
  return QObject::tr("Simulated (%n assemblies)", nullptr, tries);
}

QString statisticalTitle(const QJsonObject& statistical) {
  return QObject::tr("Statistical (Cpk %1)").arg(QString::number(numberAt(statistical, "cpk"), 'g', 4));
}

} // namespace

QString stackRowTitle(const QString& name, int index) {
  return name.trimmed().isEmpty() ? QObject::tr("Dimension %1").arg(index + 1) : name.trimmed();
}

QString stackPercent(double share) {
  const double percent = 100.0 * share;
  if (!(percent > 0.0)) {
    return QObject::tr("%1 %", "a percentage").arg(QStringLiteral("0"));
  }
  if (percent < 1e-4) {
    return QObject::tr("less than %1 %", "a percentage").arg(QStringLiteral("0.0001"));
  }
  if (percent >= 1.0) {
    return QObject::tr("%1 %", "a percentage").arg(QString::number(percent, 'f', 1));
  }
  // Two digits: 0.0092, not in powers of ten.
  const int decimals = std::min(6, 1 - static_cast<int>(std::floor(std::log10(percent))));
  return QObject::tr("%1 %", "a percentage").arg(QString::number(percent, 'f', decimals));
}

Inspection toleranceStackInspection(const QJsonObject& answer, const LengthFormat& format) {
  Inspection result;
  result.measurementWire = true;
  const std::vector<QJsonObject> rows = rowsOf(answer);
  const QJsonObject gap = objectAt(answer, "gap");
  const bool adds = addsUp(answer);
  const bool calculated = answer.value(QStringLiteral("calculated")).toBool();

  // Why it cannot be calculated: each row's own reason, else the stack's.
  QStringList reasons;
  QStringList without;
  for (std::size_t i = 0; i < rows.size(); ++i) {
    const QString title = stackRowTitle(textAt(rows[i], "name"), static_cast<int>(i));
    if (const QString error = textAt(rows[i], "error"); !error.isEmpty()) {
      reasons << QStringLiteral("%1: %2").arg(title, modelMessage(error));
    } else if (textAt(rows[i], "tolerance_from").isEmpty()) {
      without << title;
    }
  }
  if (const QString error = textAt(gap, "error"); !error.isEmpty()) {
    reasons << QObject::tr("Gap: %1").arg(modelMessage(error));
  }
  if (const QString error = textAt(answer, "error");
      reasons.isEmpty() && !error.isEmpty() && !(!without.isEmpty() && error.contains(QStringLiteral("no tolerance")))) {
    reasons << modelMessage(error);
  }
  result.error = reasons.join(QLatin1Char('\n'));
  if (!without.isEmpty()) {
    result.notices.append(warning(
        QObject::tr("Not calculated: no tolerance on %1. Give each one, or choose a General Tolerance.")
            .arg(without.join(QStringLiteral(", ")))));
  }

  // The gap of the model and of the dimensions.
  const bool hasNominal = answer.value(QStringLiteral("nominal")).isDouble();
  const bool hasGap = gap.contains(QStringLiteral("measured"));
  const double nominal = numberAt(answer, "nominal");
  const double measured = numberAt(gap, "measured");
  if (hasNominal) {
    addValue(result.values, QObject::tr("Nominal gap"), length(nominal, format),
             QObject::tr("What the dimensions add up to"));
    result.values.back().main = true;
  }
  if (hasGap) {
    addValue(result.values, QObject::tr("Gap in the model"), length(measured, format),
             QObject::tr("The distance of the two picks of Gap"));
  }
  if (hasNominal && hasGap && !adds) {
    const double difference = numberAt(gap, "difference");
    addValue(result.values, QObject::tr("Difference"), signedLength(difference, format));
    const QString said =
        difference > 0.0
            ? QObject::tr("The dimensions add up to %1, %2 more than the gap in the model (%3). A dimension is missing, "
                          "counted twice or on the wrong side.")
            : QObject::tr("The dimensions add up to %1, %2 less than the gap in the model (%3). A dimension is missing, "
                          "counted twice or on the wrong side.");
    result.notices.append(warning(
        said.arg(length(nominal, format), length(std::abs(difference), format), length(measured, format))));
  }
  if (const QString options = shownFor(answer); !options.isEmpty()) {
    addValue(result.values, QObject::tr("Calculated for"), options,
             QObject::tr("The options the design shows now: other options give other gaps"));
  }

  QStringList log;
  log << (hasNominal ? QStringLiteral("nominal %1").arg(logged(nominal)) : QStringLiteral("no nominal gap"));
  if (hasGap) {
    log << QStringLiteral("model %1 %2").arg(logged(measured), adds ? QStringLiteral("adds up")
                                                                    : QStringLiteral("does not add up"));
  }
  if (calculated) {
    const QJsonObject worst = objectAt(answer, "worst_case");
    const QJsonObject statistical = objectAt(answer, "statistical");
    const QJsonObject simulated = objectAt(answer, "simulated");
    result.groups.push_back(methodGroup(QObject::tr("Worst case"), worst, adds, format,
                                        QObject::tr("Every dimension at the end of its tolerance that is worst")));
    result.groups.push_back(methodGroup(
        statisticalTitle(statistical), statistical, adds, format,
        QObject::tr("99.73 % of the assemblies, for independent dimensions and centered processes")));
    result.groups.push_back(methodGroup(
        simulatedTitle(simulated), simulated, adds, format,
        QObject::tr("99.73 % of random assemblies; the least gap seen was %1, the largest %2")
            .arg(length(numberAt(simulated, "least_seen"), format),
                 length(numberAt(simulated, "largest_seen"), format))));
    addAssumptions(result.groups[1].values);
    addAssumptions(result.groups[2].values);
    for (const auto& [name, method] : {std::pair{"worst case", worst}, std::pair{"statistical", statistical},
                                       std::pair{"simulated", simulated}}) {
      log << QStringLiteral("%1 %2 to %3 %4")
                 .arg(QLatin1String(name), logged(numberAt(method, "minimum")), logged(numberAt(method, "maximum")),
                      loggedVerdict(method, adds));
    }
    log << QStringLiteral("outside %1").arg(stackPercent(numberAt(statistical, "outside")));
  } else {
    log << QStringLiteral("not calculated");
  }

  // Each dimension with its tolerance, and its arrow over the view.
  const Lanes lanes(answer, rows);
  TopoDS_Compound chain;
  BRep_Builder builder;
  builder.MakeCompound(chain);
  int arrows = 0;
  QJsonArray markers;
  if (const auto ends = endsOf(answer.value(QStringLiteral("gap_arrow"))); ends && lanes.drawn()) {
    TopoDS_Compound own;
    builder.MakeCompound(own);
    addMeasurementDimension(builder, own, (*ends)[0], (*ends)[1]);
    builder.Add(chain, own);
    const double shown = hasGap ? measured : nominal;
    markers.append(markerAt(QObject::tr("Gap %1").arg(length(shown, format)), (*ends)[0], (*ends)[1]));
    if (!result.values.empty()) {
      const std::size_t gapRow = hasNominal && hasGap ? 1 : 0;
      result.values[gapRow].emphasis = own;
    }
  }
  Inspection::Group listed;
  listed.title = QObject::tr("Dimensions");
  QSet<QString> names;
  for (std::size_t i = 0; i < rows.size(); ++i) {
    const QJsonObject& row = rows[i];
    if (!row.contains(QStringLiteral("nominal"))) {
      continue;
    }
    const bool opens = textAt(row, "sign") == QStringLiteral("opens");
    const int times = row.value(QStringLiteral("times")).toInt(1);
    const QString title = stackRowTitle(textAt(row, "name"), static_cast<int>(i));
    Inspection::Value value;
    value.name = unique(title, names);
    QString size = (opens ? QStringLiteral("+") : QStringLiteral("−")) + length(numberAt(row, "nominal"), format);
    if (times > 1) {
      size = QStringLiteral("%1 × %2").arg(size).arg(times);
    }
    const bool given = !textAt(row, "tolerance_from").isEmpty();
    value.value = given ? QStringLiteral("%1 %2").arg(
                              size, toleranceText(numberAt(row, "upper"), numberAt(row, "lower"), format))
                        : QObject::tr("%1, no tolerance").arg(size);
    if (textAt(row, "tolerance_from") == QStringLiteral("general")) {
      value.value = QObject::tr("%1 (general)", "a dimension with the general tolerance").arg(value.value);
    }
    QStringList tip{opens ? QObject::tr("Opens the gap") : QObject::tr("Closes the gap")};
    if (row.value(QStringLiteral("direction_unknown")).toBool()) {
      tip << QObject::tr("MitCad does not know which way this value runs: check that it runs along the stack");
    }
    value.tip = tip.join(QLatin1Char('\n'));
    if (const auto ends = endsOf(row.value(QStringLiteral("arrow"))); ends && lanes.drawn()) {
      const int lane = static_cast<int>(i) + 1;
      const gp_Pnt from = lanes.place((*ends)[0], lane);
      const gp_Pnt to = lanes.place((*ends)[1], lane);
      value.emphasis = lanes.arrow(from, to);
      if (!value.emphasis.IsNull()) {
        builder.Add(chain, value.emphasis);
        ++arrows;
        markers.append(markerAt(title, from, to));
      }
    }
    listed.values.push_back(std::move(value));
  }

  // Which dimensions matter most, the largest first.
  if (calculated) {
    Inspection::Group matters;
    matters.title = QObject::tr("Matters most in the worst case");
    QSet<QString> shares;
    QStringList order;
    for (const QJsonValue& entry : answer.value(QStringLiteral("matters_most")).toArray()) {
      const QJsonObject share = entry.toObject();
      const QString title = stackRowTitle(textAt(share, "name"), share.value(QStringLiteral("row")).toInt());
      addValue(matters.values, unique(title, shares),
               QObject::tr("%1 (%2 of variance)", "shares of the worst case and of the variance")
                   .arg(stackPercent(numberAt(share, "worst_case")), stackPercent(numberAt(share, "variance"))),
               QObject::tr("Its share of the worst case, and of the variance the statistics add up"));
      order << QStringLiteral("%1 %2").arg(title, stackPercent(numberAt(share, "worst_case")));
    }
    log << QStringLiteral("matters most %1").arg(order.join(QStringLiteral(", ")));
    result.groups.push_back(std::move(matters));
  }
  if (!listed.values.empty()) {
    result.groups.push_back(std::move(listed));
  }
  if (arrows > 0 || !markers.isEmpty()) {
    result.shape = chain;
    result.report = QJsonObject{{QStringLiteral("markers"), markers}};
  }
  log << QStringLiteral("arrows %1").arg(arrows);
  result.log = log.join(QStringLiteral("; "));

  // The whole answer as text, for what shows no rows.
  QStringList lines;
  const auto line = [](const Inspection::Value& value) {
    return QStringLiteral("<tr><td>%1</td><td>%2</td></tr>")
        .arg(value.name.toHtmlEscaped(), value.value.toHtmlEscaped());
  };
  for (const Inspection::Value& value : result.values) {
    lines << line(value);
  }
  for (const Inspection::Group& group : result.groups) {
    lines << QStringLiteral("<tr><td colspan='2'><b>%1</b></td></tr>").arg(group.title.toHtmlEscaped());
    for (const Inspection::Value& value : group.values) {
      lines << line(value);
    }
  }
  if (!lines.isEmpty()) {
    result.text = QStringLiteral("<table width='100%'>%1</table>").arg(lines.join(QString()));
  }
  return result;
}

QVector<build::ListTable> toleranceStackTables(const QJsonObject& answer, const QString& unit) {
  const std::vector<QJsonObject> rows = rowsOf(answer);
  const auto number = [&unit](double millimetres) { return fieldNumberInUnit(millimetres, unit); };
  const auto inUnit = [&unit](const QString& title) { return QStringLiteral("%1 (%2)").arg(title, unit); };
  const auto percent = [](double share) { return QString::number(100.0 * share, 'f', 2); };
  const bool calculated = answer.value(QStringLiteral("calculated")).toBool();
  const bool adds = addsUp(answer);

  std::vector<QJsonObject> shares(rows.size());
  for (const QJsonValue& entry : answer.value(QStringLiteral("matters_most")).toArray()) {
    const QJsonObject share = entry.toObject();
    const int row = share.value(QStringLiteral("row")).toInt(-1);
    if (row >= 0 && static_cast<std::size_t>(row) < shares.size()) {
      shares[static_cast<std::size_t>(row)] = share;
    }
  }
  build::ListTable dimensions;
  dimensions.heading = QObject::tr("Dimensions");
  dimensions.nameColumn = 0;
  dimensions.columns = {QObject::tr("Dimension"),
                        QObject::tr("Effect on Gap"),
                        QObject::tr("Count"),
                        inUnit(QObject::tr("Nominal")),
                        inUnit(QObject::tr("Upper Deviation")),
                        inUnit(QObject::tr("Lower Deviation")),
                        QObject::tr("Tolerance From"),
                        QObject::tr("Worst Case (%)"),
                        QObject::tr("Variance (%)")};
  for (std::size_t i = 0; i < rows.size(); ++i) {
    const QJsonObject& row = rows[i];
    const bool known = row.contains(QStringLiteral("nominal"));
    const bool given = !textAt(row, "tolerance_from").isEmpty();
    dimensions.rows.append(
        QStringList{stackRowTitle(textAt(row, "name"), static_cast<int>(i)),
                    textAt(row, "sign") == QStringLiteral("opens") ? QObject::tr("Opens") : QObject::tr("Closes"),
                    QString::number(row.value(QStringLiteral("times")).toInt(1)),
                    known ? number(numberAt(row, "nominal")) : QString(),
                    given ? number(numberAt(row, "upper")) : QString(),
                    given ? number(numberAt(row, "lower")) : QString(),
                    known ? toleranceSource(row) : modelMessage(textAt(row, "error")),
                    calculated ? percent(numberAt(shares[i], "worst_case")) : QString(),
                    calculated ? percent(numberAt(shares[i], "variance")) : QString()});
  }
  QVector<build::ListTable> tables{dimensions};

  LengthFormat plain;
  plain.unit = unit;
  if (calculated) {
    build::ListTable methods;
    methods.heading = QObject::tr("Gap");
    methods.nameColumn = 0;
    methods.columns = {QObject::tr("Method"), inUnit(QObject::tr("Least Gap")), inUnit(QObject::tr("Largest Gap")),
                       QObject::tr("Outside Target (%)"), QObject::tr("Result")};
    const QJsonObject statistical = objectAt(answer, "statistical");
    const QJsonObject simulated = objectAt(answer, "simulated");
    for (const auto& [title, method] :
         {std::pair{QObject::tr("Worst case"), objectAt(answer, "worst_case")},
          std::pair{statisticalTitle(statistical), statistical}, std::pair{simulatedTitle(simulated), simulated}}) {
      const bool spread =
          method.contains(QStringLiteral("outside")) && method.value(QStringLiteral("passed")).isBool();
      methods.rows.append(QStringList{title, number(numberAt(method, "minimum")), number(numberAt(method, "maximum")),
                                      spread ? QString::number(100.0 * numberAt(method, "outside"), 'f', 4)
                                             : QString(),
                                      verdict(method, adds, plain)});
    }
    tables.append(methods);
  }

  build::ListTable settings;
  settings.heading = QObject::tr("Calculated From");
  settings.nameColumn = 0;
  settings.columns = {QObject::tr("Setting"), QObject::tr("Value")};
  const auto add = [&settings](const QString& name, const QString& value) {
    settings.rows.append(QStringList{name, value});
  };
  if (answer.value(QStringLiteral("nominal")).isDouble()) {
    add(inUnit(QObject::tr("Nominal gap")), number(numberAt(answer, "nominal")));
  }
  const QJsonObject gap = objectAt(answer, "gap");
  if (gap.contains(QStringLiteral("measured"))) {
    add(inUnit(QObject::tr("Gap in the model")), number(numberAt(gap, "measured")));
  }
  const QJsonObject target = objectAt(answer, "target");
  if (target.value(QStringLiteral("least")).isDouble()) {
    add(inUnit(QObject::tr("Least gap allowed")), number(numberAt(target, "least")));
  }
  if (target.value(QStringLiteral("largest")).isDouble()) {
    add(inUnit(QObject::tr("Largest gap allowed")), number(numberAt(target, "largest")));
  }
  if (const QString options = shownFor(answer); !options.isEmpty()) {
    add(QObject::tr("Calculated for"), options);
  }
  if (calculated) {
    add(QObject::tr("Assumes"), QObject::tr("Independent dimensions, centered processes"));
  } else if (const QString error = textAt(answer, "error"); !error.isEmpty()) {
    add(QObject::tr("Not calculated"), modelMessage(error));
  }
  tables.append(settings);
  return tables;
}

} // namespace mitcad
