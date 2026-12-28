// SPDX-License-Identifier: MIT
// Manufacturing Check (mitcad#7292; app/command-notes/manufacturing-check.md)
// in the Inspect group after Interference: whether each component can be
// made by its Manufacturing Method, one component at a time as model jobs,
// each result shown as it comes (ManufacturingCheckView, by the host's
// showManufacturingCheck). OK keeps it in the Analysis folder, not drawn.
#include <algorithm>
#include <cmath>
#include <limits>
#include <memory>
#include <mutex>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QLatin1String>
#include <QtLogging>
#include <QtMath>

#include "../browser/DocumentHost.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelWorker.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "ManufacturingCheck.hpp"

namespace mitcad::cmd {
namespace {

const QString kCheckBodies = QStringLiteral("bodies");
const QString kCheckPull = QStringLiteral("pull");
const QString kCheckFlip = QStringLiteral("flip");
const QString kCheckLimits = QStringLiteral("limits");
const QString kCheckComponents = QStringLiteral("components");
const QString kCheckStatus = QStringLiteral("status");

// The panel's last answer, for one opening of it: which limits it offers
// and what their defaults are. (Locked: an inspection of a native window
// runs on the model's worker.)
class CheckAnswer {
public:
  QJsonObject get() const {
    const std::lock_guard<std::mutex> lock(m_mutex);
    return m_answer;
  }
  void set(const QJsonObject& answer) {
    const std::lock_guard<std::mutex> lock(m_mutex);
    m_answer = answer;
  }

private:
  mutable std::mutex m_mutex;
  QJsonObject m_answer;
};

bool checksMethod(const QJsonObject& answer, const QString& method) {
  const QJsonArray components = answer.value(kCheckComponents).toArray();
  return std::any_of(components.begin(), components.end(), [&method](const QJsonValue& value) {
    return value.toObject().value(QStringLiteral("method")).toString() == method;
  });
}

QString limitId(const ManufacturingLimit& limit) { return QString::fromLatin1(limit.key); }

// Whether the user gives the limit for this check.
bool limitTyped(const CommandState& state, const ManufacturingLimit& limit) {
  return !state.text(limitId(limit)).trimmed().isEmpty();
}

QString limitsHeading(const QString& method) {
  if (method == QLatin1String("Sheet Metal")) {
    return QObject::tr("Limits of sheet metal");
  }
  if (method == QLatin1String("Milling")) {
    return QObject::tr("Limits of milling");
  }
  if (method == QLatin1String("3D Printing")) {
    return QObject::tr("Limits of 3D printing");
  }
  return QObject::tr("Limits of injection molding");
}

InputDef limitInput(const ManufacturingLimit& limit, const std::shared_ptr<CheckAnswer>& last, bool first) {
  const ValueKind kind = limit.unit == ManufacturingLimit::Unit::Length  ? ValueKind::Length
                         : limit.unit == ManufacturingLimit::Unit::Angle ? ValueKind::Angle
                                                                         : ValueKind::Unitless;
  const QString id = limitId(limit);
  const QString method = QString::fromLatin1(limit.method);
  InputDef input = valueInput(id, QCoreApplication::translate("QObject", limit.label), kind, QString());
  input.withTooltip(QCoreApplication::translate("QObject", limit.tooltip))
      .withStepMinimum(0.0, limit.unit != ManufacturingLimit::Unit::Angle)
      .withVisible([last, limit](const CommandState&) {
        return manufacturingDefault(last->get(), limit, QStringLiteral("mm")).shown;
      })
      .withAuto([last, limit](const CommandState&, const CommandContext& context) {
        return manufacturingDefault(last->get(), limit, context.lengthUnit()).value;
      })
      .withRowNote([last, limit](const CommandState& state, const CommandContext& context) {
        const ManufacturingDefault known = manufacturingDefault(last->get(), limit, context.lengthUnit());
        return limitTyped(state, limit)
                   ? QObject::tr("Set for this check, in place of %1").arg(known.value).toHtmlEscaped()
                   : known.source.toHtmlEscaped();
      })
      // ↺ brings the default back.
      .withMark(
          [limit](const CommandState& state) {
            return limitTyped(state, limit)
                       ? FieldMark{QObject::tr("Back to the default"), QStringLiteral("reset-formula"),
                                   QObject::tr("Reset")}
                       : FieldMark{};
          },
          [id](CommandState& state, const CommandContext&) {
            state.setText(id, QString());
            state.setExpression(id, QString());
            state.setValue(id, std::numeric_limits<double>::quiet_NaN());
            qDebug().noquote() << QStringLiteral("Manufacturing limit %1 back to its default").arg(id);
          });
  if (first) {
    input
        .withHeading(limitsHeading(method), [](const CommandState&) { return true; },
                     [method](const CommandState& state, const CommandContext&) {
                       int set = 0;
                       for (const ManufacturingLimit& one : manufacturingLimits()) {
                         set += method == QLatin1String(one.method) && limitTyped(state, one) ? 1 : 0;
                       }
                       return set == 0 ? QObject::tr("the defaults")
                                       : QObject::tr("%n set for this check", nullptr, set);
                     })
        .withHeadingRemembered(QStringLiteral("manufacturing_check.%1").arg(id));
  }
  return input;
}

// The bodies of the selection that are not in the design at the timeline
// marker (deleted since the check was kept).
QList<int> goneCheckBodies(const Selection& items, const CommandContext& context) {
  QStringList present;
  for (const QJsonValue& value : context.queryArray(QStringLiteral("bodies"))) {
    present << value.toObject().value(QStringLiteral("uid")).toString();
  }
  QList<int> gone;
  for (int i = 0; i < items.size(); ++i) {
    if (!present.contains(items[i].owner)) {
      gone << i;
    }
  }
  return gone;
}

// The panel's values as a kept check's definition, or what is wrong.
Built checkDefinition(const CommandState& state, const CommandContext& context) {
  const Selection& items = state.items(kCheckBodies);
  if (const QList<int> gone = goneCheckBodies(items, context); !gone.isEmpty()) {
    return Built::failure(gone.size() == 1
                              ? QObject::tr("A body of %1 is gone: remove it from the list").arg(QObject::tr("Bodies"))
                              : QObject::tr("Some bodies of %1 are gone: remove them from the list")
                                    .arg(QObject::tr("Bodies")),
                          kCheckBodies);
  }
  QJsonObject definition{{QStringLiteral("type"), QStringLiteral("manufacturing")}};
  // A component placed many times is checked once: a body by its uid.
  QJsonArray bodies;
  for (const SelectionItem& item : items) {
    if (!bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  if (!bodies.isEmpty()) {
    definition.insert(kCheckBodies, bodies);
  }
  QJsonObject limits;
  for (const ManufacturingLimit& limit : manufacturingLimits()) {
    if (!limitTyped(state, limit)) {
      continue;
    }
    const double value = state.value(limitId(limit));
    if (!std::isfinite(value)) {
      return Built::failure(QObject::tr("%1: check the value.").arg(QCoreApplication::translate("QObject", limit.label)),
                            limitId(limit));
    }
    // Degrees without what the way over radians leaves at their end.
    limits.insert(limitId(limit), limit.unit == ManufacturingLimit::Unit::Angle
                                      ? std::round(qRadiansToDegrees(value) * 1e9) / 1e9
                                      : value);
  }
  if (!limits.isEmpty()) {
    definition.insert(kCheckLimits, limits);
  }
  const Selection& pull = state.items(kCheckPull);
  if (!pull.isEmpty()) {
    definition.insert(kCheckPull, pull.first().reference());
    if (!pull.first().occurrence.isEmpty()) {
      definition.insert(QStringLiteral("occurrence"), pull.first().occurrence);
    }
    if (state.checked(kCheckFlip)) {
      definition.insert(kCheckFlip, true);
    }
  }
  return Built::of(definition);
}

// One component's check, a model job with its progress and Cancel in the
// window (as Interference's).
QJsonObject checkComponent(const CommandContext& context, const QJsonObject& request, const QString& stage) {
  if (const auto* host = dynamic_cast<const CommandHost*>(&context)) {
    return const_cast<CommandHost*>(host)->jobQuery(request, stage);
  }
  return context.queryObject(request);
}

void showCheck(const CommandContext& context, const QJsonObject& answer) {
  if (const auto* host = dynamic_cast<const CommandHost*>(&context)) {
    const_cast<CommandHost*>(host)->showManufacturingCheck(answer);
  }
}

Inspection inspectManufacturing(const CommandState& state, const CommandContext& context, CheckAnswer& last) {
  Inspection result;
  const Built built = checkDefinition(state, context);
  if (!built.error.isEmpty()) {
    result.error = built.error;
    return result;
  }
  QJsonObject request = built.def;
  request.remove(QStringLiteral("type"));
  request.insert(QStringLiteral("query"), QStringLiteral("manufacturing_check"));
  if (const auto* host = dynamic_cast<const DocumentHost*>(&context); host && !host->projectFolder().isEmpty()) {
    request.insert(QStringLiteral("project"), host->projectFolder()); // its tool libraries
  }
  // First the components with what is known of them; then those that
  // changed, one at a time.
  QJsonObject listing = request;
  listing.insert(QStringLiteral("check"), false);
  QJsonObject answer = context.queryObject(listing);
  if (const QString error = answer.value(QStringLiteral("error")).toString(); !error.isEmpty()) {
    last.set(QJsonObject());
    showCheck(context, QJsonObject());
    result.error = modelMessage(error);
    return result;
  }
  last.set(answer);
  std::vector<QJsonObject> waiting;
  for (const QJsonValue& value : answer.value(kCheckComponents).toArray()) {
    const QJsonObject component = value.toObject();
    if (component.value(kCheckStatus).toString() == QLatin1String("waiting")) {
      waiting.push_back(component);
    }
  }
  int number = 0;
  for (QJsonObject component : waiting) {
    ++number;
    component.insert(kCheckStatus, QStringLiteral("checking"));
    answer = withManufacturingResult(answer, component);
    showCheck(context, answer);
    QJsonObject one = request;
    one.insert(kCheckBodies, component.value(kCheckBodies));
    const QString name = component.value(QStringLiteral("name")).toString();
    try {
      const QJsonObject checked = checkComponent(
          context, one,
          waiting.size() == 1
              ? QObject::tr("Checking %1").arg(name)
              : QObject::tr("Checking %1 (%2 of %3)")
                    .arg(name, QString::number(number), QString::number(static_cast<int>(waiting.size()))));
      const QJsonObject of = checked.value(kCheckComponents).toArray().at(0).toObject();
      if (!of.isEmpty()) {
        component = of;
      } else {
        component.insert(kCheckStatus, QStringLiteral("failed"));
        component.insert(QStringLiteral("error"), checked.value(QStringLiteral("error")));
      }
    } catch (const ComputationCancelled&) {
      answer = withManufacturingWaiting(answer, QStringLiteral("canceled"));
      last.set(answer);
      showCheck(context, answer);
      throw;
    }
    answer = withManufacturingResult(answer, component);
    last.set(answer);
  }
  // Those with findings first, once all are known: rows do not move under
  // the pointer while the check goes on.
  answer = sortedManufacturingAnswer(answer);
  last.set(answer);
  showCheck(context, answer);
  result.text = manufacturingSummary(answer);
  result.log = QStringLiteral("%1, %2 worked out").arg(manufacturingLog(answer)).arg(waiting.size());
  return result;
}

} // namespace

CommandDef manufacturingCheckCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("inspect.manufacturing_check");
  def.name = QObject::tr("Manufacturing Check");
  def.icon = QStringLiteral("manufacturing-check");
  def.tooltip = QObject::tr("Whether each component can be made by its method, and what to change");
  def.keywords = {QStringLiteral("design for manufacturing"), QStringLiteral("dfm"),
                  QStringLiteral("manufacturability"),        QStringLiteral("sheet metal"),
                  QStringLiteral("milling"),                  QStringLiteral("3d printing"),
                  QStringLiteral("injection molding"),        QStringLiteral("undercut")};
  def.changesNoDesign = true;
  def.keepsAnalysis = true;
  const auto last = std::make_shared<CheckAnswer>();
  const auto molded = [last](const CommandState& state) {
    return !state.items(kCheckPull).isEmpty() || checksMethod(last->get(), QStringLiteral("Injection Molding"));
  };
  def.inputs = {
      selectionInput(kCheckBodies, QObject::tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(QObject::tr("The bodies whose components to check; none: every visible solid body"))
          .withOnChange([](CommandState& state, const CommandContext& model) {
            state.setMissingItems(kCheckBodies, goneCheckBodies(state.items(kCheckBodies), model));
          }),
      selectionInput(kCheckPull, QObject::tr("Pull Direction"), kPlaneKinds | kAxisKinds, 0, 1)
          .withAccepts([](const SelectionItem& item) { return isPlanar(item) || isStraightLine(item); })
          .withVisible(molded)
          .withTooltip(QObject::tr("A plane's normal, an axis or a straight edge; none: the axis with the fewest undercuts")),
      flipInput(kCheckFlip, QObject::tr("Flip"))
          .withVisible([](const CommandState& state) { return !state.items(kCheckPull).isEmpty(); })
          .withTooltip(QObject::tr("Pull the other way")),
  };
  QString method;
  for (const ManufacturingLimit& limit : manufacturingLimits()) {
    const QString of = QString::fromLatin1(limit.method);
    def.inputs.push_back(limitInput(limit, last, of != method));
    method = of;
  }
  def.init = [last](CommandState&, const CommandContext&) { last->set(QJsonObject()); };
  def.enabled = [&context] { return hasBodies(context); };
  def.build = checkDefinition;
  // A kept check opened from the Analysis folder: its bodies, those gone
  // since marked, and its limits.
  def.load = [last](const QJsonObject& analysis, CommandState& state, const CommandContext& model) {
    last->set(QJsonObject());
    const Selection bodies = bodiesOf(analysis.value(kCheckBodies).toArray());
    state.setItems(kCheckBodies, bodies);
    state.setMissingItems(kCheckBodies, goneCheckBodies(bodies, model));
    SelectionItem pull = itemOf(analysis.value(kCheckPull), model);
    if (pull.isValid()) {
      pull.occurrence = analysis.value(QStringLiteral("occurrence")).toString();
      state.setItems(kCheckPull, {pull});
    }
    state.setChecked(kCheckFlip, analysis.value(kCheckFlip).toBool());
    const QJsonObject limits = analysis.value(kCheckLimits).toObject();
    for (const ManufacturingLimit& limit : manufacturingLimits()) {
      const QJsonValue value = limits.value(QLatin1String(limit.key));
      const QString unit = limit.unit == ManufacturingLimit::Unit::Length  ? QStringLiteral(" mm")
                           : limit.unit == ManufacturingLimit::Unit::Angle ? QStringLiteral(" deg")
                                                                           : QString();
      state.setText(limitId(limit),
                    value.isDouble() ? QString::number(value.toDouble(), 'g', 12) + unit : QString());
    }
  };
  def.inspect = [last](const CommandState& state, const CommandContext& model) {
    return inspectManufacturing(state, model, *last);
  };
  // The limits offered follow the components' methods.
  def.inspected = [](const Inspection&) { return true; };
  return def;
}

} // namespace mitcad::cmd
