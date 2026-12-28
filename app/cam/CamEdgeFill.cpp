// SPDX-License-Identifier: MIT
#include "cam/CamEdgeFill.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QDebug>

#include "../mcp/LogNames.hpp"

namespace mitcad::cam {

namespace {
const QString kPicks = QStringLiteral("geometry");
// The state's record: under each clicked edge the edges it brought.
const QString kFilled = QStringLiteral("edge_fill");
// Whether the picked edges close: {"open": bool}.
const QString kOpen = QStringLiteral("edges_open");
// The ids of the picks that nobody clicked, and of those among them that
// lead straight across where the outline goes round.
const QString kAdded = QStringLiteral("edges_added");
const QString kAcross = QStringLiteral("edges_across");
const QString kIds = QStringLiteral("ids");

QString idOf(const SelectionItem& item) {
  return QStringLiteral("%1|%2|%3").arg(item.owner, item.name, item.occurrence);
}

QJsonObject asked(const SelectionItem& on, const CommandState& state, bool anyHeight) {
  QJsonArray picked;
  for (const SelectionItem& item : state.items(kPicks)) {
    if (item.kind == SelectKind::Edge && item.owner == on.owner && item.occurrence == on.occurrence &&
        item.name != on.name) {
      picked.append(item.name);
    }
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("cam_edge_path")},
                    {QStringLiteral("setup"), state.choice(QStringLiteral("setup")).toInt()},
                    {QStringLiteral("body"), on.owner},
                    {QStringLiteral("picked"), picked},
                    {QStringLiteral("any_height"), anyHeight}};
  if (!on.occurrence.isEmpty()) {
    query.insert(QStringLiteral("occurrence"), on.occurrence);
  }
  return query;
}

// As asked(), with `on` among the picks.
QJsonObject allAsked(const SelectionItem& on, const CommandState& state, bool anyHeight) {
  QJsonObject query = asked(on, state, anyHeight);
  QJsonArray all = query.value(QStringLiteral("picked")).toArray();
  all.append(on.name);
  query.insert(QStringLiteral("picked"), all);
  return query;
}

// The answer's edges as picks beside `on`.
Selection edgesOf(const QJsonObject& answer, const SelectionItem& on) {
  Selection out;
  for (const QJsonValue& edge : answer.value(QStringLiteral("edges")).toArray()) {
    out.append(SelectionItem{SelectKind::Edge, on.owner, edge.toString(), QString(), on.occurrence});
  }
  return out;
}

// The ids of the answer's edges of `key`.
QJsonArray idsOf(const QJsonObject& answer, const char* key, const SelectionItem& on) {
  QJsonArray out;
  for (const QJsonValue& edge : answer.value(QLatin1String(key)).toArray()) {
    out.append(idOf(SelectionItem{SelectKind::Edge, on.owner, edge.toString(), QString(), on.occurrence}));
  }
  return out;
}

// Keeps in the state's list `key` what is still held, with `more`.
void keep(CommandState& state, const QString& key, const QJsonArray& more) {
  QJsonArray all = state.object(key).value(kIds).toArray();
  for (const QJsonValue& id : more) {
    all.append(id);
  }
  const Selection& items = state.items(kPicks);
  QJsonArray held;
  for (const QJsonValue& id : std::as_const(all)) {
    const QString name = id.toString();
    if (!held.contains(id) && std::any_of(items.cbegin(), items.cend(),
                                          [&name](const SelectionItem& item) { return idOf(item) == name; })) {
      held.append(id);
    }
  }
  state.setObject(key, {{kIds, held}});
}

// The picks of the state's list `key`.
Selection listed(const CommandState& state, const QString& key) {
  const QJsonArray ids = state.object(key).value(kIds).toArray();
  Selection out;
  for (const SelectionItem& item : state.items(kPicks)) {
    if (ids.contains(idOf(item))) {
      out.append(item);
    }
  }
  return out;
}

void picked(const SelectionItem& item, CommandState& state, EdgeFill& fill, bool anyHeight) {
  if (item.kind != SelectKind::Edge) {
    return;
  }
  QJsonObject query = asked(item, state, anyHeight);
  if (query.value(QStringLiteral("picked")).toArray().isEmpty()) {
    return;
  }
  query.insert(QStringLiteral("to"), item.name);
  query.insert(QStringLiteral("small"), true);
  // What nobody clicked says nothing of how long the edges still to be
  // clicked are.
  QJsonArray brought;
  for (const SelectionItem& edge : listed(state, kAdded)) {
    if (edge.owner == item.owner && edge.occurrence == item.occurrence && edge.name != item.name) {
      brought.append(edge.name);
    }
  }
  query.insert(QStringLiteral("brought"), brought);
  try {
    const QJsonObject answer = fill.ask(query);
    const Selection edges = edgesOf(answer, item);
    if (!edges.isEmpty()) {
      QJsonArray names;
      for (const SelectionItem& edge : edges) {
        state.items(kPicks).append(edge);
        names.append(idOf(edge));
      }
      QJsonObject filled = state.object(kFilled);
      filled.insert(idOf(item), names);
      state.setObject(kFilled, filled);
      keep(state, kAdded, names);
      keep(state, kAcross, idsOf(answer, "across", item));
      qDebug().noquote() << QStringLiteral("Edges between the picks: %1").arg(edges.size());
    }
  } catch (const std::exception& e) {
    // (The pick alone, as without it: the model says what is wrong.)
    qDebug().noquote() << QStringLiteral("No edges between the picks: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
}

// The edges a pick taken out had brought go with it; then whether the
// Boundary is open.
void changed(CommandState& state, const CommandContext& context, EdgeFill& fill, bool anyHeight) {
  Selection& items = state.items(kPicks);
  const auto held = [&items](const QString& id) {
    return std::any_of(items.cbegin(), items.cend(), [&id](const SelectionItem& item) { return idOf(item) == id; });
  };
  QJsonObject filled = state.object(kFilled);
  for (const QString& pick : filled.keys()) {
    if (held(pick)) {
      continue;
    }
    const QJsonArray gone = filled.take(pick).toArray();
    items.removeIf([&gone](const SelectionItem& item) { return gone.contains(idOf(item)); });
  }
  state.setObject(kFilled, filled);
  // Those that Close Boundary and Select Path to Here just gave.
  keep(state, kAdded, std::exchange(fill.added, {}));
  keep(state, kAcross, std::exchange(fill.across, {}));
  if (!anyHeight) {
    return;
  }
  const auto edge = std::find_if(items.cbegin(), items.cend(),
                                 [](const SelectionItem& item) { return item.kind == SelectKind::Edge; });
  bool open = false;
  bool closed = false;
  if (edge != items.cend()) {
    QJsonObject query = allAsked(*edge, state, true);
    query.insert(QStringLiteral("small"), true);
    try {
      closed = context.query(query).toObject().value(QStringLiteral("closed")).toBool();
      open = !closed;
    } catch (const std::exception&) {
      // (Said by the operation itself.)
    }
  }
  state.setObject(kOpen, {{QStringLiteral("open"), open}, {QStringLiteral("closed"), closed}});
}
} // namespace

void fillEdges(InputDef& input, bool anyHeight, const std::shared_ptr<EdgeFill>& fill) {
  input.withOnPick(
      [anyHeight, fill](const SelectionItem& item, CommandState& state, const CommandContext&) {
        picked(item, state, *fill, anyHeight);
      },
      false);
  input.withOnChange([before = input.onChange, anyHeight, fill](CommandState& state, const CommandContext& context) {
    if (before) {
      before(state, context);
    }
    changed(state, context, *fill, anyHeight);
  });
  input.lighterPick = [](const SelectionItem& item, const CommandState& state) {
    const QString id = idOf(item);
    const QJsonObject filled = state.object(kFilled);
    return !filled.contains(id) && std::any_of(filled.begin(), filled.end(),
                                               [&id](const QJsonValue& ids) { return ids.toArray().contains(id); });
  };
}

InputNote boundaryNote(const CommandState& state) {
  const QJsonObject said = state.object(kOpen);
  InputNote note;
  const Selection added = listed(state, kAdded);
  if (said.value(QStringLiteral("open")).toBool()) {
    note.text = QCoreApplication::translate("CamEdgeFill", "The boundary is open.");
    note.actions = {QCoreApplication::translate("CamEdgeFill", "Close Boundary")};
  } else if (said.value(QStringLiteral("closed")).toBool() && !added.isEmpty()) {
    note.text = QCoreApplication::translate("CamEdgeFill", "The boundary closes by %n edge(s) that you did not pick.",
                                            nullptr, static_cast<int>(added.size()));
    note.hover = added;
  }
  if (const Selection across = listed(state, kAcross); !across.isEmpty()) {
    note.notice = QCoreApplication::translate(
        "CamEdgeFill",
        "The way leads down a wall and straight across on %n added edge(s), where other edges go round. To go round, "
        "take out the edge you picked last and pick an edge of the way round first.",
        nullptr, static_cast<int>(across.size()));
    note.noticeLevel = NoticeLevel::Warning;
    note.hover = across;
  }
  return note;
}

InputDef openBoundaryNote(std::function<void()> close) {
  return noteInput(QStringLiteral("open_boundary"), boundaryNote,
                   [close = std::move(close)](int, const CommandState&, const CommandContext&) { close(); })
      .withVisible([](const CommandState& state) { return !boundaryNote(state).isEmpty(); });
}

Selection edgesTo(const SelectionItem& on, const CommandState& state, EdgeFill& fill, bool anyHeight) {
  QJsonObject query = asked(on, state, anyHeight);
  query.insert(QStringLiteral("to"), on.name);
  const QJsonObject answer = fill.ask(query);
  fill.added = idsOf(answer, "edges", on);
  fill.across = idsOf(answer, "across", on);
  Selection out = edgesOf(answer, on);
  out.append(SelectionItem{SelectKind::Edge, on.owner, on.name, QString(), on.occurrence});
  return out;
}

Selection closingEdges(const CommandState& state, EdgeFill& fill) {
  const Selection& items = state.items(kPicks);
  const auto edge = std::find_if(items.crbegin(), items.crend(),
                                 [](const SelectionItem& item) { return item.kind == SelectKind::Edge; });
  if (edge == items.crend()) {
    return {};
  }
  const QJsonObject answer = fill.ask(allAsked(*edge, state, true));
  fill.added = idsOf(answer, "edges", *edge);
  fill.across = idsOf(answer, "across", *edge);
  return edgesOf(answer, *edge);
}

} // namespace mitcad::cam
