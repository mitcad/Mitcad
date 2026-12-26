// SPDX-License-Identifier: MIT
// Leaders and offsets between a sheet's views, and a model space view
// placed by a point (mitcad#5816, app/COMMANDS.md "Drawings: linked
// leaders, offsets and plots placed by a point"): commands of the app's own
// on the drafting command line, as Plot to Sheet is (draftInput hands their
// input here), so that their points take the drafting snaps, their options
// are links and typed words, and Esc ends them changing nothing.
//
// Each point is picked as a link's point is kept (linkEndAt): on a design
// view the point its Line's clicks snap to (an edge's end, a middle, a
// centre, a point along a centerline), on a model space view the point of
// its drafting nearest the click (`drafting_viewport_snap`: a block
// reference's points too), elsewhere the sheet's own point.
//
// - Linked Leader: the arrowhead's point, the other end (on the symbol),
//   then its text or Enter for none (`add_drawing_link` of a leader).
// - View Offset: the fixed point, the point of the view that moves, the
//   direction (Horizontal or Vertical), then the distance, or Enter for
//   the one there is now, its default (`add_drawing_link` of an offset): the
//   distance typed and shown in the units and format of the fixed point's
//   space (the plan's, the model's, the paper's), which the model reads and
//   writes (`drawing_link_distance`, mitcad#6174).
// - Place by Point: a point of a model space view's drafting, then where it
//   goes on the sheet (`drafting_edit_viewport`'s anchor): placed once.
// - Edit Link: a click near a leader's or an offset's point, then its
//   Distance, its Text or Remove (`edit_drawing_link`,
//   `delete_drawing_link`).
//
// While a point is chosen the previews are drawn at the point the click
// will take (mitcad#6174, LinkTarget): Plot to Sheet's base point too.
#include "DrawingWorkspace.hpp"

#include <cmath>
#include <exception>
#include <optional>

#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLineF>
#include <QLocale>
#include <QPainter>
#include <QPen>
#include <QRectF>
#include <QTimer>

#include "../browser/DocumentHost.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "DraftBackground.hpp"
#include "DraftCommandLine.hpp"
#include "DraftSnap.hpp"
#include "DraftingTiles.hpp"
#include "DrawingSheetView.hpp"
#include "ViewportPlacing.hpp"

namespace mitcad::drawings {

namespace {

// How near a link's point a click picks it for Edit Link, sheet mm.
constexpr double kLinkPickReach = 4.0;

// The command line's names of the four commands, by tool number.
QString linkCommandName(int tool) {
  switch (tool) {
  case 1:
    return QStringLiteral("linkedleader");
  case 2:
    return QStringLiteral("viewoffset");
  case 3:
    return QStringLiteral("placebypoint");
  case 4:
    return QStringLiteral("editlink");
  default:
    return QString();
  }
}

// Which of them a typed name starts (1 to 4), 0 none: their names as the
// completion lists them, any case, with or without spaces, and their
// aliases.
int typedLinkCommand(const QString& text) {
  QString name = text.trimmed().toLower();
  name.remove(QLatin1Char(' '));
  for (int tool = 1; tool <= 4; ++tool) {
    if (name == linkCommandName(tool)) {
      return tool;
    }
  }
  if (name == QLatin1String("lle")) {
    return 1;
  }
  if (name == QLatin1String("vof")) {
    return 2;
  }
  if (name == QLatin1String("pbp")) {
    return 3;
  }
  if (name == QLatin1String("elk")) {
    return 4;
  }
  return 0;
}

QJsonObject linkOptionJson(const QString& id, const QString& name) {
  return QJsonObject{{QStringLiteral("id"), id}, {QStringLiteral("name"), name}};
}

QJsonArray linkPointJson(const QPointF& p) { return QJsonArray{p.x(), p.y()}; }

QPointF linkPointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
}

QString linkCompact(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

// A sheet length for the log: up to three decimals, no "-0".
QString linkNumber(double value) { return QString::number(std::round(value * 1000.0) / 1000.0 + 0.0, 'g', 10); }

QString linkPointText(const QPointF& p) { return QStringLiteral("%1,%2").arg(linkNumber(p.x()), linkNumber(p.y())); }

} // namespace

void DrawingWorkspace::startLinkTool(int tool) {
  if (!isOpen() || m_cutSheet || linkCommandName(tool).isEmpty()) {
    return;
  }
  // An open drawing sketch is finished first (mitcad#6819): the views are
  // clicked on the sheet.
  afterOpenSketch(linkCommandName(tool), [this, tool] {
    // A command running ends first, as Esc ends it (startDraftCommand).
    if (!m_draftLine->runningCommand().isEmpty()) {
      m_draftLine->cancel();
    }
    qDebug().noquote() << QStringLiteral("Drafting command from the toolbar: %1").arg(linkCommandName(tool));
    m_draftLine->giveText(linkCommandName(tool));
    m_draftLine->field()->setFocus(Qt::OtherFocusReason);
  });
}

bool DrawingWorkspace::linkTakes(const QJsonObject& input) const {
  if (m_link.tool != LinkTool::None) {
    return true;
  }
  if (!m_draftLine->runningCommand().isEmpty() ||
      input.value(QStringLiteral("input")).toString() != QLatin1String("text")) {
    return false;
  }
  return typedLinkCommand(input.value(QStringLiteral("text")).toString()) != 0;
}

QJsonObject DrawingWorkspace::linkInput(const QJsonObject& input) {
  const QString kind = input.value(QStringLiteral("input")).toString();
  dropLinkTarget();
  QJsonObject response;
  if (m_link.tool == LinkTool::None) {
    const int tool = typedLinkCommand(input.value(QStringLiteral("text")).toString());
    if (m_modelShown) {
      response = QJsonObject{{QStringLiteral("message"), tr("Go to a sheet: it works on a sheet's views.")}};
    } else {
      m_link = LinkState();
      m_link.tool = static_cast<LinkTool>(tool);
      qDebug().noquote() << QStringLiteral("Drawing %1 started on sheet %2").arg(linkCommandName(tool)).arg(m_sheet + 1);
      response = linkPrompt();
    }
  } else if (kind == QLatin1String("cancel")) {
    response = linkEnd(false);
  } else if (kind == QLatin1String("point")) {
    response = linkPoint(linkPointOf(input.value(QStringLiteral("at"))));
  } else if (kind == QLatin1String("option")) {
    response = linkOption(input.value(QStringLiteral("id")).toString());
  } else if (kind == QLatin1String("text")) {
    response = linkText(input.value(QStringLiteral("text")).toString());
  } else {
    response = linkPrompt();
  }
  // As the model's answers are logged (draftInput), for the UI tests.
  qDebug().noquote() << QStringLiteral("Drafting command line: %1").arg(linkCompact(response));
  return response;
}

QJsonObject DrawingWorkspace::linkPrompt(const QString& message) const {
  QString text;
  QString ask = QStringLiteral("point");
  QString answerDefault;
  QJsonArray options;
  switch (m_link.tool) {
  case LinkTool::Leader:
    if (m_link.step == 0) {
      text = tr("Point the arrow goes to, on a view");
    } else if (m_link.step == 1) {
      text = tr("Other end, on the symbol");
    } else {
      text = tr("Text of the leader, or Enter for none");
      ask = QStringLiteral("text");
    }
    break;
  case LinkTool::Offset:
    if (m_link.step == 0) {
      text = tr("Fixed point: on a view, on its drafting or on the sheet");
    } else if (m_link.step == 1) {
      text = tr("Point of the view to move");
    } else if (m_link.step == 2) {
      text = tr("Direction of the offset");
      ask = QStringLiteral("option");
      options.append(linkOptionJson(QStringLiteral("x"), tr("Horizontal")));
      options.append(linkOptionJson(QStringLiteral("y"), tr("Vertical")));
      answerDefault = m_link.axis == QLatin1String("y") ? tr("Vertical") : tr("Horizontal");
    } else {
      text = tr("Distance");
      ask = QStringLiteral("text");
      answerDefault = m_link.distance;
    }
    break;
  case LinkTool::PlaceByPoint:
    text = m_link.step == 0 ? tr("Point of a model space view's drafting") : tr("Where the point goes on the sheet");
    break;
  case LinkTool::Edit:
    if (m_link.step == 0) {
      text = tr("Leader or offset to change: click one of its points");
    } else if (m_link.step == 1) {
      text = tr("What to change");
      ask = QStringLiteral("option");
      if (m_link.linkType == QLatin1String("offset")) {
        options.append(linkOptionJson(QStringLiteral("distance"), tr("Distance")));
      } else {
        options.append(linkOptionJson(QStringLiteral("text"), tr("Text")));
      }
      options.append(linkOptionJson(QStringLiteral("remove"), tr("Remove")));
    } else if (m_link.step == 2) {
      text = tr("New distance");
      ask = QStringLiteral("text");
      answerDefault = m_link.distance;
    } else {
      text = tr("New text, or Enter for none");
      ask = QStringLiteral("text");
    }
    break;
  case LinkTool::None:
    break;
  }
  QJsonObject prompt{{QStringLiteral("prompt"), text}, {QStringLiteral("ask"), ask}};
  if (!answerDefault.isEmpty()) {
    prompt.insert(QStringLiteral("default"), answerDefault);
  }
  if (!options.isEmpty()) {
    prompt.insert(QStringLiteral("options"), options);
  }
  QJsonObject response{{QStringLiteral("command"), linkCommandName(static_cast<int>(m_link.tool))},
                       {QStringLiteral("prompt"), prompt}};
  if (!message.isEmpty()) {
    response.insert(QStringLiteral("message"), message);
  }
  return response;
}

std::optional<QJsonObject> DrawingWorkspace::linkEndAt(const QPointF& at, QPointF* onSheet, QString* why,
                                                       QJsonObject* found) {
  const int view = m_sheetView->viewAt(at);
  if (view <= 0) {
    // The sheet's own point.
    if (onSheet != nullptr) {
      *onSheet = at;
    }
    return QJsonObject{{QStringLiteral("at"), linkPointJson(at)}};
  }
  // A model space view: the point of its drafting nearest the click.
  bool drafting = true;
  QJsonObject snapped;
  try {
    snapped = m_host.model().queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_viewport_snap")},
                                                     {QStringLiteral("drawing"), m_drawing},
                                                     {QStringLiteral("view"), view},
                                                     {QStringLiteral("at"), linkPointJson(at)}});
  } catch (const std::exception&) {
    // A design view (it shows no drafting).
    drafting = false;
  }
  if (drafting) {
    if (!snapped.value(QStringLiteral("entity")).isString()) {
      if (why != nullptr) {
        *why = tr("Nothing of the drafting is there: click an end, a center or a block's insertion point.");
      }
      return std::nullopt;
    }
    if (onSheet != nullptr) {
      *onSheet = linkPointOf(snapped.value(QStringLiteral("at")));
    }
    if (found != nullptr) {
      *found = snapped;
    }
    return QJsonObject{{QStringLiteral("view"), view},
                       {QStringLiteral("entity"), snapped.value(QStringLiteral("entity"))},
                       {QStringLiteral("point"), snapped.value(QStringLiteral("point"))}};
  }
  // A design view: the point its Line's clicks snap to.
  QJsonObject answer;
  try {
    answer = m_host.model().queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                                                    {QStringLiteral("drawing"), m_drawing},
                                                    {QStringLiteral("sheet"), m_sheet},
                                                    {QStringLiteral("view"), view},
                                                    {QStringLiteral("at"), linkPointJson(at)},
                                                    {QStringLiteral("want"), QStringLiteral("snap")}});
  } catch (const std::exception& e) {
    if (why != nullptr) {
      *why = mitcad::modelMessage(QString::fromUtf8(e.what()));
    }
    return std::nullopt;
  }
  const QJsonArray point = answer.value(QStringLiteral("at")).toArray();
  if (!answer.value(QStringLiteral("pick")).isObject() || point.size() != 2) {
    if (why != nullptr) {
      *why = tr("Nothing of the model is there: click an edge's end, a center or a centerline.");
    }
    return std::nullopt;
  }
  if (onSheet != nullptr) {
    *onSheet = linkPointOf(point);
  }
  if (found != nullptr) {
    *found = answer;
  }
  return QJsonObject{{QStringLiteral("view"), view}, {QStringLiteral("pick"), answer.value(QStringLiteral("pick"))}};
}

QJsonObject DrawingWorkspace::linkPoint(const QPointF& at) {
  if (m_modelShown) {
    return linkPrompt(tr("Click on the sheet."));
  }
  QPointF onSheet = at;
  QString why;
  switch (m_link.tool) {
  case LinkTool::Leader:
  case LinkTool::Offset: {
    if (m_link.step > 1) {
      return linkPrompt();
    }
    const std::optional<QJsonObject> end = linkEndAt(at, &onSheet, &why);
    if (!end) {
      return linkPrompt(why);
    }
    if (m_link.step == 0) {
      m_link.first = *end;
      m_link.firstAt = onSheet;
      m_link.step = 1;
    } else {
      if (m_link.tool == LinkTool::Offset && !end->contains(QStringLiteral("view"))) {
        return linkPrompt(tr("Click a point of the view to move, not the sheet."));
      }
      m_link.second = *end;
      m_link.secondAt = onSheet;
      m_link.step = 2;
      // The offset's direction offered: the longer way between the points.
      const QPointF d = m_link.secondAt - m_link.firstAt;
      m_link.axis = std::abs(d.y()) > std::abs(d.x()) ? QStringLiteral("y") : QStringLiteral("x");
    }
    qDebug().noquote() << QStringLiteral("Drawing %1 point %2: %3")
                              .arg(linkCommandName(static_cast<int>(m_link.tool)))
                              .arg(m_link.step)
                              .arg(linkCompact(*end));
    m_sheetView->update();
    return linkPrompt();
  }
  case LinkTool::PlaceByPoint: {
    if (m_link.step == 0) {
      const int view = m_sheetView->viewAt(at);
      const std::optional<QJsonObject> end = view > 0 ? linkEndAt(at, &onSheet, &why) : std::nullopt;
      if (!end || !end->contains(QStringLiteral("entity"))) {
        return linkPrompt(why.isEmpty() ? tr("Click a point of a model space view's drafting.") : why);
      }
      m_link.view = end->value(QStringLiteral("view")).toInt();
      m_link.model = linkPointOf(end->value(QStringLiteral("point")));
      m_link.firstAt = onSheet;
      m_link.step = 1;
      m_sheetView->update();
      return linkPrompt();
    }
    // Where it goes: snapped as a link's point is, on any view but its own.
    QPointF target = at;
    if (linkSnapsOn(m_sheetView->viewAt(at))) {
      if (!linkEndAt(at, &target, &why)) {
        target = at;
      }
    }
    const QJsonObject command{
        {QStringLiteral("cmd"), QStringLiteral("drafting_edit_viewport")},
        {QStringLiteral("drawing"), m_drawing},
        {QStringLiteral("view"), m_link.view},
        {QStringLiteral("anchor"), QJsonObject{{QStringLiteral("model"), linkPointJson(m_link.model)},
                                               {QStringLiteral("at"), linkPointJson(target)}}}};
    if (!run(command)) {
      return linkPrompt(mitcad::modelMessage(m_host.lastError()));
    }
    return linkEnd(true);
  }
  case LinkTool::Edit: {
    if (m_link.step != 0) {
      return linkPrompt();
    }
    QJsonObject listed;
    try {
      listed = m_host.model().queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("drawing_links")},
                                                      {QStringLiteral("drawing"), m_drawing},
                                                      {QStringLiteral("sheet"), m_sheet}});
    } catch (const std::exception& e) {
      return linkPrompt(mitcad::modelMessage(QString::fromUtf8(e.what())));
    }
    double nearest = kLinkPickReach;
    for (const QJsonValue& value : listed.value(QStringLiteral("links")).toArray()) {
      const QJsonObject link = value.toObject();
      for (const QJsonValue& end : link.value(QStringLiteral("ends")).toArray()) {
        if (!end.isArray()) {
          continue;
        }
        const double d = QLineF(linkPointOf(end), at).length();
        if (d < nearest) {
          nearest = d;
          m_link.link = link.value(QStringLiteral("id")).toInt();
          m_link.linkType = link.value(QStringLiteral("type")).toString();
        }
      }
    }
    if (m_link.link == 0) {
      return linkPrompt(tr("No leader or offset has a point there."));
    }
    m_link.step = 1;
    return linkPrompt();
  }
  case LinkTool::None:
    break;
  }
  return linkPrompt();
}

QJsonObject DrawingWorkspace::linkOption(const QString& id) {
  if (m_link.tool == LinkTool::Offset && m_link.step == 2 && (id == QLatin1String("x") || id == QLatin1String("y"))) {
    m_link.axis = id;
    m_link.step = 3;
    m_link.distance = linkDistance(nullptr, nullptr).value(QStringLiteral("shown")).toString();
    return linkPrompt();
  }
  if (m_link.tool == LinkTool::Edit && m_link.step == 1) {
    if (id == QLatin1String("remove")) {
      if (!run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("delete_drawing_link")},
                           {QStringLiteral("drawing"), m_drawing},
                           {QStringLiteral("link"), m_link.link}})) {
        return linkPrompt(mitcad::modelMessage(m_host.lastError()));
      }
      return linkEnd(true);
    }
    if (id == QLatin1String("distance") && m_link.linkType == QLatin1String("offset")) {
      m_link.step = 2;
      m_link.distance = linkDistance(nullptr, nullptr).value(QStringLiteral("shown")).toString();
      return linkPrompt();
    }
    if (id == QLatin1String("text") && m_link.linkType == QLatin1String("leader")) {
      m_link.step = 3;
      return linkPrompt();
    }
  }
  return linkPrompt(tr("Choose one of the options."));
}

QJsonObject DrawingWorkspace::linkText(const QString& text) {
  const QString typed = text.trimmed();
  // A point typed, on the sheet.
  if ((m_link.tool == LinkTool::Leader || m_link.tool == LinkTool::Offset) && m_link.step < 2) {
    if (const std::optional<QPointF> point = typedPoint(typed)) {
      return linkPoint(*point);
    }
  }
  // An option by its name or its first letter.
  const QJsonArray options =
      linkPrompt().value(QStringLiteral("prompt")).toObject().value(QStringLiteral("options")).toArray();
  if (!options.isEmpty()) {
    if (typed.isEmpty()) {
      // Enter: the default direction.
      if (m_link.tool == LinkTool::Offset && m_link.step == 2) {
        return linkOption(m_link.axis.isEmpty() ? QStringLiteral("x") : m_link.axis);
      }
      return linkPrompt();
    }
    for (const QJsonValue& value : options) {
      const QJsonObject option = value.toObject();
      const QString id = option.value(QStringLiteral("id")).toString();
      const QString name = option.value(QStringLiteral("name")).toString();
      if (typed.compare(name, Qt::CaseInsensitive) == 0 || typed.compare(id, Qt::CaseInsensitive) == 0 ||
          (typed.size() == 1 && name.startsWith(typed, Qt::CaseInsensitive))) {
        return linkOption(id);
      }
    }
    return linkPrompt(tr("“%1” is not an answer to this step.").arg(typed));
  }
  return linkFinish(typed);
}

QJsonObject DrawingWorkspace::linkFinish(const QString& typed) {
  if (m_link.tool == LinkTool::Leader && m_link.step == 2) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_drawing_link")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("sheet"), m_sheet},
                        {QStringLiteral("type"), QStringLiteral("leader")},
                        {QStringLiteral("first"), m_link.first},
                        {QStringLiteral("second"), m_link.second}};
    if (!typed.isEmpty()) {
      command.insert(QStringLiteral("text"), typed);
    }
    if (!run(command)) {
      return linkPrompt(mitcad::modelMessage(m_host.lastError()));
    }
    return linkEnd(true);
  }
  if (m_link.tool == LinkTool::Offset && m_link.step == 3) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_drawing_link")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("sheet"), m_sheet},
                        {QStringLiteral("type"), QStringLiteral("offset")},
                        {QStringLiteral("first"), m_link.first},
                        {QStringLiteral("second"), m_link.second},
                        {QStringLiteral("axis"), m_link.axis}};
    // Enter: the distance there is now, as it is, not as it is written.
    if (!typed.isEmpty()) {
      QString why;
      const std::optional<double> distance = linkDistanceTyped(typed, &why);
      if (!distance) {
        return linkPrompt(why);
      }
      command.insert(QStringLiteral("distance"), *distance);
    }
    if (!run(command)) {
      return linkPrompt(mitcad::modelMessage(m_host.lastError()));
    }
    return linkEnd(true);
  }
  if (m_link.tool == LinkTool::Edit && m_link.step >= 2) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_link")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("link"), m_link.link}};
    if (m_link.step == 2) {
      // Enter: the distance it has, nothing to change.
      if (typed.isEmpty()) {
        return linkEnd(true);
      }
      QString why;
      const std::optional<double> distance = linkDistanceTyped(typed, &why);
      if (!distance) {
        return linkPrompt(why);
      }
      command.insert(QStringLiteral("distance"), *distance);
    } else {
      command.insert(QStringLiteral("text"), typed);
    }
    if (!run(command)) {
      return linkPrompt(mitcad::modelMessage(m_host.lastError()));
    }
    return linkEnd(true);
  }
  return linkPrompt();
}

QJsonObject DrawingWorkspace::linkEnd(bool done, const QString& message) {
  const QString name = linkCommandName(static_cast<int>(m_link.tool));
  m_link = LinkState();
  dropLinkTarget();
  qDebug().noquote() << QStringLiteral("Drawing %1 %2").arg(name, done ? QStringLiteral("finished")
                                                                         : QStringLiteral("cancelled"));
  if (m_sheetView != nullptr) {
    m_sheetView->update();
  }
  QJsonObject response{{QStringLiteral("command"), QString()},
                       {QStringLiteral("ended"), done ? QStringLiteral("finished") : QStringLiteral("cancelled")}};
  if (!message.isEmpty()) {
    response.insert(QStringLiteral("message"), message);
  }
  return response;
}

QJsonObject DrawingWorkspace::linkDistance(const QString* typed, QString* why) const {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_link_distance")},
                    {QStringLiteral("drawing"), m_drawing}};
  if (m_link.tool == LinkTool::Edit) {
    query.insert(QStringLiteral("link"), m_link.link);
  } else {
    query.insert(QStringLiteral("sheet"), m_sheet);
    query.insert(QStringLiteral("first"), m_link.first);
    query.insert(QStringLiteral("second"), m_link.second);
    query.insert(QStringLiteral("axis"), m_link.axis);
  }
  if (typed != nullptr) {
    query.insert(QStringLiteral("text"), *typed);
  }
  try {
    return m_host.model().queryObject(query);
  } catch (const std::exception& e) {
    if (why != nullptr) {
      *why = mitcad::modelMessage(QString::fromUtf8(e.what()));
    }
    return {};
  }
}

std::optional<double> DrawingWorkspace::linkDistanceTyped(const QString& typed, QString* why) const {
  // A decimal comma where the user's numbers have one, as a point.
  QString text = typed;
  if (QLocale().decimalPoint() == QLatin1String(",")) {
    text.replace(QLatin1Char(','), QLatin1Char('.'));
  }
  const QJsonObject answer = linkDistance(&text, why);
  if (answer.isEmpty()) {
    return std::nullopt;
  }
  const QJsonValue value = answer.value(QStringLiteral("typed"));
  if (!value.isDouble()) {
    if (why != nullptr) {
      *why = tr("“%1” is not a distance: type a number, or feet and inches such as 12'6\".").arg(typed);
    }
    return std::nullopt;
  }
  return value.toDouble();
}

void DrawingWorkspace::linkPointer(std::optional<QPointF> at) {
  if (m_link.tool == LinkTool::None) {
    return;
  }
  linkTargetMoved(at);
}

// --- The point a click will take (mitcad#6174) -------------------------------

bool DrawingWorkspace::linkTargets() const {
  if (!isOpen() || m_modelShown || m_sheetView == nullptr) {
    return false;
  }
  if (m_plot.active) {
    return !m_plot.fromSheet && m_plot.step == PlotStep::Place && m_plot.basePoint.has_value();
  }
  switch (m_link.tool) {
  case LinkTool::Leader:
  case LinkTool::Offset:
    return m_link.step < 2;
  case LinkTool::PlaceByPoint:
    return true;
  case LinkTool::Edit:
  case LinkTool::None:
    break;
  }
  return false;
}

bool DrawingWorkspace::linkSnapsOn(int view) const {
  if (view <= 0) {
    return false;
  }
  if (m_plot.active || m_link.tool != LinkTool::PlaceByPoint) {
    return true;
  }
  // Place by Point: its first point is a model space view's, its second one
  // any view's but the one it moves.
  return m_link.step == 0 ? modelSpaceViewport(view).has_value() : view != m_link.view;
}

void DrawingWorkspace::linkTargetMoved(std::optional<QPointF> pointer) {
  if (!pointer || !linkTargets()) {
    dropLinkTarget();
    return;
  }
  // Told again where it rests: asked already, or about to be.
  if (m_linkTarget.pointer == pointer) {
    return;
  }
  m_linkTarget.pointer = pointer;
  if (!linkSnapsOn(m_sheetView->viewAt(*pointer))) {
    if (m_linkTargetTimer != nullptr) {
      m_linkTargetTimer->stop();
    }
    setLinkTarget(*pointer, 0, {});
    return;
  }
  if (m_linkTargetTimer == nullptr) {
    // Spaced as the hover's picks are (hoverRequested).
    m_linkTargetTimer = new QTimer(this);
    m_linkTargetTimer->setSingleShot(true);
    m_linkTargetTimer->setInterval(m_hoverTimer->interval());
    connect(m_linkTargetTimer, &QTimer::timeout, this, [this] { askLinkTarget(); });
  }
  if (!m_linkTargetTimer->isActive()) {
    m_linkTargetTimer->start();
  }
}

void DrawingWorkspace::askLinkTarget() {
  if (!m_linkTarget.pointer || !linkTargets()) {
    return;
  }
  const QPointF pointer = *m_linkTarget.pointer;
  const int view = m_sheetView->viewAt(pointer);
  if (!linkSnapsOn(view)) {
    setLinkTarget(pointer, 0, {});
    return;
  }
  if (m_host.modelBusy()) {
    // Asked once the job is done, as the hover's picks are (mitcad#753).
    if (!m_linkTargetWaits) {
      m_linkTargetWaits = true;
      m_host.whenIdle(this, [this] {
        m_linkTargetWaits = false;
        askLinkTarget();
      });
    }
    return;
  }
  QPointF at = pointer;
  QJsonObject found;
  if (linkEndAt(pointer, &at, nullptr, &found)) {
    setLinkTarget(at, view, found);
  } else {
    // Nothing to hold on to there: a placed view goes to the pointer.
    setLinkTarget(pointer, 0, {});
  }
}

void DrawingWorkspace::setLinkTarget(const QPointF& at, int view, const QJsonObject& found) {
  m_linkTarget.at = at;
  m_linkTarget.snap = found.value(QStringLiteral("snap")).toString();
  // A design view's snap is marked as Line's hover marks it.
  const QJsonArray marks = found.value(QStringLiteral("items")).toArray();
  if (m_linkTarget.marked || !marks.isEmpty()) {
    m_sheetView->setHoverMarks(marks);
    m_linkTarget.marked = !marks.isEmpty();
  }
  // Each point held once; the pointer once as it comes off them, not at
  // each move.
  const QString key = view > 0 ? QStringLiteral("%1 on view %2").arg(linkPointText(at)).arg(view)
                               : QStringLiteral("at the pointer");
  if (key != m_linkTarget.logged) {
    m_linkTarget.logged = key;
    QString line = view > 0 ? key : QStringLiteral("at the pointer %1").arg(linkPointText(at));
    if (const std::optional<QRectF> frame = linkTargetFrame()) {
      line += QStringLiteral(", frame %1 to %2")
                  .arg(linkPointText(frame->topLeft()), linkPointText(frame->bottomRight()));
    }
    qDebug().noquote() << QStringLiteral("Drawing link target: %1").arg(line);
  }
  m_sheetView->update();
}

void DrawingWorkspace::dropLinkTarget() {
  if (m_linkTargetTimer != nullptr) {
    m_linkTargetTimer->stop();
  }
  if (!m_linkTarget.pointer) {
    return;
  }
  const bool marked = m_linkTarget.marked;
  m_linkTarget = LinkTarget();
  if (m_sheetView != nullptr) {
    if (marked) {
      m_sheetView->setHoverMarks(QJsonArray());
    }
    m_sheetView->update();
  }
}

std::optional<QRectF> DrawingWorkspace::linkTargetFrame() const {
  if (m_plot.active) {
    const std::optional<ViewportPlacement> placement = plotPlacement();
    if (placement) {
      return viewportFrame(*placement, m_plot.mmPerUnit);
    }
    return std::nullopt;
  }
  if (m_link.tool != LinkTool::PlaceByPoint || m_link.step != 1 || !m_linkTarget.at) {
    return std::nullopt;
  }
  const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(m_link.view);
  if (!viewport) {
    return std::nullopt;
  }
  return viewport->frame.translated(*m_linkTarget.at - m_link.firstAt);
}

void DrawingWorkspace::paintLinkPreview(QPainter& painter,
                                        const std::function<QPointF(const QPointF&)>& toWidget) const {
  if (m_link.tool == LinkTool::None || m_link.step != 1 || m_modelShown || !m_linkTarget.at) {
    return;
  }
  if (m_link.tool == LinkTool::PlaceByPoint) {
    // The view where it will stand: its drafting (its frame alone while
    // Preview drawing views while placing is off, as Plot to Sheet's).
    const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(m_link.view);
    const std::optional<QRectF> frame = linkTargetFrame();
    if (viewport && frame) {
      ViewportPlacement placed = viewport->placement;
      placed.place += *m_linkTarget.at - m_link.firstAt;
      const auto tiles = m_viewportTiles.constFind(m_link.view);
      const bool drawn = m_viewPreviewsOn && tiles != m_viewportTiles.cend();
      paintPlacedView(painter, toWidget, drawn ? &tiles.value() : nullptr, placed, viewport->mmPerUnit, *frame);
    }
  }
  // From the first point to where the click lands, dashed in the previews'
  // color.
  const QColor color = viewColor(ColorRole::SketchPreview, draftBackgroundIsDark(m_sheetView->paperColor()));
  QPen dashed(color, 1.0, Qt::DashLine);
  dashed.setCosmetic(true);
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  painter.setPen(dashed);
  painter.drawLine(toWidget(m_link.firstAt), toWidget(*m_linkTarget.at));
  painter.restore();
}

void DrawingWorkspace::paintLinkTarget(QPainter& painter,
                                       const std::function<QPointF(const QPointF&)>& toWidget) const {
  // The drafting's object snap in a model space view, marked as the
  // drafting commands mark theirs.
  if (!m_linkTarget.at || m_linkTarget.snap.isEmpty()) {
    return;
  }
  DraftSnap snap;
  snap.valid = true;
  snap.point = *m_linkTarget.at;
  snap.snap = m_linkTarget.snap;
  painter.save();
  sketch::paintSnapMarker(painter, draftSnapMarker(snap), toWidget(snap.point),
                          themeColor(ColorRole::Handle, draftBackgroundDark(true)));
  painter.restore();
}

} // namespace mitcad::drawings
