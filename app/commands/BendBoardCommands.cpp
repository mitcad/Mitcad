// SPDX-License-Identifier: MIT
// Bend Board (reference/manufacturing.md, "Bend Board"): bends a board that
// earlier Kerf Cuts cut around each kerf, each Kerf Cuts by its own Amount. In the Solid tab's
// Modify group, right after Kerf Cuts. The panel lists the Kerf Cuts of the
// picked board that no Bend Board bends yet, each with a check and its Amount,
// and shows what the preview found (the preview report's `bend_board`).
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QPair>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

// The fixed choices' labels, for the catalogues (docs/translations.md, "Fixed
// choices"): the panel translates them in the context Choice.
[[maybe_unused]] static const char* const kBendBoardCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "From End"),
    QT_TRANSLATE_NOOP("Choice", "Other End"),
};

namespace mitcad::cmd {
namespace {

const QString kBoard = QStringLiteral("board");
const QString kBends = QStringLiteral("bends");
const QString kUse = QStringLiteral("use");
const QString kAmount = QStringLiteral("amount");
const QString kFixed = QStringLiteral("fixed");
const QString kResult = QStringLiteral("result");
// A row's Kerf Cuts: its uid and its name, kept in the row's state (the
// check's label shows the name).
const QString kUid = QStringLiteral("uid");
const QString kName = QStringLiteral("name");
// The bends of the last preview (the report's `bend_board`).
const QString kReport = QStringLiteral("report");
// The Bend Board being edited (empty when adding), kept in the state: its own
// Kerf Cuts stay in the list when the board is picked again.
const QString kOwn = QStringLiteral("own");

const QString kFromEnd = QStringLiteral("from_end");
const QString kOtherEnd = QStringLiteral("other_end");

const Choices kFixes = {
    {kFromEnd, QStringLiteral("From End")},
    {kOtherEnd, QStringLiteral("Other End")},
};

QString rowKey(int row, const QString& id) { return CommandState::rowKey(kBends, row, id); }

// The Kerf Cuts of `body` before the Bend Board `own` (empty: before the
// timeline marker, where a new one is added), in the timeline order, that no
// Bend Board other than `own` bends yet, as {uid, name}.
struct KerfCutsOfBoard {
  QString uid;
  QString name;
};

QVector<KerfCutsOfBoard> unbentKerfCuts(const QString& body, const QString& own, const CommandContext& context) {
  QVector<KerfCutsOfBoard> found;
  QSet<QString> bent;
  QJsonArray timeline;
  int marker = 0;
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    timeline = answer.value(QStringLiteral("features")).toArray();
    marker = answer.value(QStringLiteral("marker")).toInt();
  } catch (const std::exception&) {
    return found;
  }
  const auto defOf = [&context](const QString& uid) {
    try {
      return context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
          .value(QStringLiteral("def"))
          .toObject();
    } catch (const std::exception&) {
      return QJsonObject();
    }
  };
  // The Bend Boards first, then the Kerf Cuts before this Bend Board.
  for (const QJsonValue& value : timeline) {
    const QJsonObject entry = value.toObject();
    const QString uid = str(entry, "uid");
    if (str(entry, "type") != QStringLiteral("bend_board") || uid == own) {
      continue;
    }
    for (const QJsonValue& bend : defOf(uid).value(kBends).toArray()) {
      bent.insert(bend.toObject().value(QStringLiteral("kerf_cuts")).toString());
    }
  }
  for (int i = 0; i < timeline.size(); ++i) {
    const QJsonObject entry = timeline[i].toObject();
    const QString uid = str(entry, "uid");
    if (own.isEmpty() ? i >= marker : uid == own) {
      break;
    }
    if (str(entry, "type") != QStringLiteral("kerf_cuts") || entry.value(QStringLiteral("suppressed")).toBool() ||
        bent.contains(uid)) {
      continue;
    }
    if (str(defOf(uid), "body") == body) {
      found.push_back({uid, str(entry, "name")});
    }
  }
  return found;
}

// Sets a row's Kerf Cuts, checked or not, at an Amount: the text is
// evaluated again by the panel (NaN), as a size the panel worked out.
void setRow(CommandState& state, int row, const KerfCutsOfBoard& kerfCuts, bool use, const QString& amount) {
  state.setText(rowKey(row, kUid), kerfCuts.uid);
  state.setText(rowKey(row, kName), kerfCuts.name);
  state.setChecked(rowKey(row, kUse), use);
  state.setText(rowKey(row, kAmount), amount);
  state.setValue(rowKey(row, kAmount), std::numeric_limits<double>::quiet_NaN());
}

// A board lists its Kerf Cuts that no other Bend Board bends yet, all checked
// at 100; a Kerf Cuts already listed (the board picked again) keeps its check
// and Amount.
void listRows(CommandState& state, const CommandContext& context) {
  const Selection& board = state.items(kBoard);
  const QVector<KerfCutsOfBoard> found =
      board.isEmpty() ? QVector<KerfCutsOfBoard>() : unbentKerfCuts(board.first().owner, state.text(kOwn), context);
  QHash<QString, QPair<bool, QString>> kept;
  for (int i = 0; i < state.rows(kBends); ++i) {
    kept.insert(state.text(rowKey(i, kUid)), {state.checked(rowKey(i, kUse)), state.text(rowKey(i, kAmount))});
  }
  state.setRows(kBends, static_cast<int>(found.size()));
  for (int i = 0; i < found.size(); ++i) {
    const auto old = kept.value(found[i].uid, {true, QStringLiteral("100")});
    setRow(state, i, found[i], old.first, old.second);
  }
}

// A number with three significant digits and no trailing zeros ("1.1",
// "0.09", "280").
QString plainNumber(double value) {
  if (!(value > 0.0) || !std::isfinite(value)) {
    return QStringLiteral("0");
  }
  const int decimals = std::min(6, std::max(0, 2 - static_cast<int>(std::floor(std::log10(value)))));
  QString text = QString::number(value, 'f', decimals);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text;
}

// A length for the result line: in the document's unit.
QString lengthIn(double millimetres, const CommandContext& context) {
  return plainNumber(millimetres / context.unitMillimetres()) + QLatin1Char(' ') + context.lengthUnit();
}

// An angle in degrees, to a tenth.
QString degrees(double value) { return number(std::round(value * 10.0) / 10.0); }

// The result lines, one per bend, from the preview's report.
InputNote resultNote(const CommandState& state, const CommandContext& context) {
  const QJsonArray bends = state.object(kReport).value(QStringLiteral("bends")).toArray();
  QStringList lines;
  for (const QJsonValue& value : bends) {
    const QJsonObject bend = value.toObject();
    const double turned = bend.value(QStringLiteral("turned_deg")).toDouble();
    const double target = bend.value(QStringLiteral("target_deg")).toDouble();
    const bool partial = turned < target - 1e-6;
    const bool otherWay = bend.value(QStringLiteral("other_way")).toBool();
    QStringList parts;
    if (target > 360.0 + 1e-6) {
      // A helix: in turns.
      const QString turns = number(std::round(turned / 360.0 * 100.0) / 100.0);
      parts << (partial ? QObject::tr("bent %1 of %2 turns").arg(turns, number(std::round(target / 360.0 * 100.0) / 100.0))
                        : QObject::tr("bent %1 turns").arg(turns));
    } else {
      parts << (partial ? (otherWay ? QObject::tr("bent %1° of %2° the other way") : QObject::tr("bent %1° of %2°"))
                              .arg(degrees(turned), degrees(target))
                        : (otherWay ? QObject::tr("bent %1° the other way") : QObject::tr("bent %1°"))
                              .arg(degrees(turned)));
    }
    if (partial) {
      // The count as %n (docs/ui-conventions.md, "Counts").
      parts << QObject::tr("%n hinge(s) at %1°", nullptr, bend.value(QStringLiteral("hinges")).toInt())
                   .arg(degrees(bend.value(QStringLiteral("per_hinge_deg")).toDouble()));
    }
    const double opening = bend.value(QStringLiteral("opening")).toDouble();
    parts << (opening > 1e-6 ? QObject::tr("kerfs %1 open").arg(lengthIn(opening, context)) : QObject::tr("kerfs closed"));
    const QJsonValue radius = bend.value(QStringLiteral("radius"));
    if (!partial && radius.isDouble()) {
      parts << QObject::tr("radius %1").arg(lengthIn(radius.toDouble(), context));
    }
    const QString uid = bend.value(QStringLiteral("kerf_cuts")).toString();
    lines << QStringLiteral("%1: %2").arg(context.featureName(uid), parts.join(QStringLiteral(" · ")));
  }
  if (lines.isEmpty()) {
    return InputNote{};
  }
  return InputNote{lines.join(QLatin1Char('\n')), {}, {}};
}

} // namespace

CommandDef bendBoardCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.bend_board");
  def.name = QObject::tr("Bend Board");
  def.icon = QStringLiteral("bend_board");
  def.tooltip = QObject::tr("Bends a board cut by Kerf Cuts around each kerf");
  def.keywords = {QStringLiteral("kerf"), QStringLiteral("bend"), QStringLiteral("wood"), QStringLiteral("fold"),
                  QStringLiteral("curve"), QStringLiteral("hinge")};
  def.featureType = QStringLiteral("bend_board");
  def.inputs = {
      selectionInput(kBoard, QObject::tr("Board"), SelectKind::Body, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The board the Kerf Cuts cut, to bend"))
          .withOnChange([](CommandState& state, const CommandContext& model) { listRows(state, model); }),
      // One row per Kerf Cuts of the board that no Bend Board bends yet: the
      // rows follow the board, so they have no Add button (a Kerf Cuts left
      // for a later Bend Board is unchecked).
      listInput(kBends, QObject::tr("Bends"),
                {checkInput(kUse, QObject::tr("Kerf Cuts"), true)
                     .withTooltip(QObject::tr("Whether this Bend Board bends this Kerf Cuts"))
                     .withLabel([](const CommandState& row) { return row.text(kName); }),
                 valueInput(kAmount, QObject::tr("Amount"), ValueKind::Unitless, QStringLiteral("100"))
                     .withSlider(0, 100, 0)
                     .withStepMinimum(0.0)
                     .withTooltip(QObject::tr("How far this Kerf Cuts' bend is made, in per cent: 0 is flat, 100 the "
                                              "Kerf Cuts' angle"))},
                QString(), QObject::tr("Bend %1"), 0),
      choiceInput(kFixed, QObject::tr("Fixed"), kFixes, kFromEnd)
          .withTooltip(QObject::tr("Which end of the row of hinges stays where it is")),
      noteInput(
          kResult, [&context](const CommandState& state) { return resultNote(state, context); },
          [](int, const CommandState&, const CommandContext&) {}),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& board = state.items(kBoard);
    if (board.isEmpty()) {
      return result;
    }
    QJsonArray bends;
    for (int i = 0; i < state.rows(kBends); ++i) {
      const CommandState row = state.row(kBends, i);
      if (row.checked(kUse)) {
        bends.append(QJsonObject{{QStringLiteral("kerf_cuts"), row.text(kUid)}, {kAmount, row.expression(kAmount)}});
      }
    }
    if (bends.isEmpty()) {
      return Built::failure(state.rows(kBends) == 0 ? QObject::tr("This board has no Kerf Cuts left to bend.")
                                                    : QObject::tr("Check at least one Kerf Cuts to bend."),
                            state.rows(kBends) == 0 ? kBoard : kBends);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("bend_board")}, {kBends, bends}};
    if (state.choice(kFixed) == kOtherEnd) {
      result.def.insert(kFixed, kOtherEnd);
    }
    return result;
  };

  // The bends the preview found, for the result lines: the panel is shown
  // again (from the cached preview) when they changed.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonObject bends = report.value(QStringLiteral("bend_board")).toObject();
    if (bends == state.object(kReport)) {
      return false;
    }
    state.setObject(kReport, bends);
    return true;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonArray bends = feature.value(kBends).toArray();
    // The board: where the first Kerf Cuts cuts.
    QString body;
    if (!bends.isEmpty()) {
      try {
        body = str(context
                       .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                     {QStringLiteral("uid"), bends.first().toObject().value(QStringLiteral("kerf_cuts"))}})
                       .value(QStringLiteral("def"))
                       .toObject(),
                   "body");
      } catch (const std::exception&) {
        body.clear();
      }
    }
    state.setItems(kBoard, {SelectionItem{SelectKind::Body, body, QString(), QString()}});
    state.setText(kOwn, str(feature, "uid"));
    state.setChoice(kFixed, feature.value(kFixed).toString() == kOtherEnd ? kOtherEnd : kFromEnd);
    // The bends first, each at its Amount, then the board's other Kerf Cuts
    // that no other Bend Board bends, unchecked, to add.
    const QVector<KerfCutsOfBoard> free = unbentKerfCuts(body, str(feature, "uid"), context);
    int row = 0;
    QSet<QString> listed;
    for (const QJsonValue& value : bends) {
      const QJsonObject bend = value.toObject();
      const QString uid = bend.value(QStringLiteral("kerf_cuts")).toString();
      state.setText(rowKey(row, kUid), uid);
      state.setText(rowKey(row, kName), context.featureName(uid));
      state.setChecked(rowKey(row, kUse), true);
      loadCount(state, rowKey(row, kAmount), bend.value(kAmount), feature, context);
      listed.insert(uid);
      ++row;
    }
    for (const KerfCutsOfBoard& kerfCuts : free) {
      if (!listed.contains(kerfCuts.uid)) {
        setRow(state, row++, kerfCuts, false, QStringLiteral("100"));
      }
    }
    state.setRows(kBends, row);
    state.setObject(kReport, QJsonObject());
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    int bends = 0;
    for (int i = 0; i < state.rows(kBends); ++i) {
      bends += state.row(kBends, i).checked(kUse) ? 1 : 0;
    }
    return QStringLiteral("Added bend board, %1 bend(s)").arg(bends);
  };
  return def;
}

} // namespace mitcad::cmd
