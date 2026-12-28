// SPDX-License-Identifier: MIT
#include "CutterChoice.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <utility>

#include <QCoreApplication>
#include <QJsonValue>
#include <QObject>
#include <QtLogging>

#include "../framework/LengthUnits.hpp"
#include "../mcp/LogNames.hpp"
#include "../print/LibraryPlaces.hpp"

namespace mitcad::cmd {

const QString kCutterInput = QStringLiteral("cutter");
const QString kCutterTyped = QStringLiteral("typed");

namespace {

const QString kNote = QStringLiteral("cutter_note");
// The tool the sizes came from, as the feature keeps it, and the depth of
// the previewed cut.
const QString kOrigin = QStringLiteral("cutter_origin");
const QString kDepth = QStringLiteral("cutter_depth");

QString text(const QJsonObject& object, const char* field) { return object.value(QLatin1String(field)).toString(); }

QString keyOf(const QJsonObject& tool) { return text(tool.value(QStringLiteral("cutter")).toObject(), "key"); }

// Each tool of the list with its group.
void eachTool(const CutterList& list, const std::function<void(const QJsonObject& group, const QJsonObject& tool)>& take) {
  for (const QJsonArray* groups : {&list.design, &list.libraries}) {
    for (const QJsonValue& value : *groups) {
      const QJsonObject group = value.toObject();
      for (const QJsonValue& tool : group.value(QStringLiteral("tools")).toArray()) {
        take(group, tool.toObject());
      }
    }
  }
}

// "T3 6 mm flat" on a machine, the name alone in a tool library.
QString toolText(const QJsonObject& tool) {
  const QString name = text(tool.value(QStringLiteral("cutter")).toObject(), "name");
  const int number = tool.value(QStringLiteral("number")).toInt();
  return number > 0 ? QStringLiteral("T%1 %2").arg(number).arg(name) : name;
}

QString headingOf(const QJsonObject& group) {
  return QStringLiteral("%1 › %2").arg(placeName(text(group, "place")), text(group, "name"));
}

// The cut's depth the preview found (mm); 0 when it is not known.
double cutDepth(const CommandState& state) {
  return state.object(kDepth).value(QStringLiteral("mm")).toDouble();
}

bool tooShort(const QJsonObject& tool, double depth) {
  const double flutes = tool.value(QStringLiteral("flute_length")).toDouble();
  return depth > 0.0 && flutes > 0.0 && flutes < depth - 1e-6;
}

// The sizes a person knows by name; the others change with "other sizes".
QString sizeName(const QString& size) {
  if (size == QLatin1String("diameter")) {
    return QObject::tr("diameter");
  }
  if (size == QLatin1String("flute_length")) {
    return QObject::tr("flute length");
  }
  if (size == QLatin1String("bit.radius")) {
    return QObject::tr("radius");
  }
  if (size == QLatin1String("tip_diameter") || size == QLatin1String("bit.tip_diameter")) {
    return QObject::tr("tip diameter");
  }
  if (size == QLatin1String("bit.bearing")) {
    return QObject::tr("bearing diameter");
  }
  return {};
}

// "diameter 6.35 mm (was 6 mm), flute length 25 mm (was 22 mm)" for the
// sizes that differ; "other sizes" when none of them has a name; empty when
// the tool is as it was.
QString changedSizes(const QJsonObject& before, const QJsonObject& now, const QString& unit) {
  QStringList keys = before.keys() + now.keys();
  keys.removeDuplicates();
  keys.sort();
  QStringList named;
  bool changed = false;
  for (const QString& key : std::as_const(keys)) {
    const bool both = before.contains(key) && now.contains(key);
    if (both && std::abs(before.value(key).toDouble() - now.value(key).toDouble()) < 1e-6) {
      continue;
    }
    changed = true;
    const QString name = sizeName(key);
    if (both && !name.isEmpty()) {
      named << QObject::tr("%1 %2 (was %3)")
                   .arg(name, lengthToRead(now.value(key).toDouble(), unit), lengthToRead(before.value(key).toDouble(), unit));
    }
  }
  if (!changed) {
    return {};
  }
  // A router bit's diameter is listed as the tool's and as the bit's: once.
  named.removeDuplicates();
  return named.isEmpty() ? QObject::tr("other sizes") : named.join(QStringLiteral(", "));
}

QJsonArray groupsOf(const QJsonValue& answer) {
  return answer.toObject().value(QStringLiteral("groups")).toArray();
}

int toolsIn(const QJsonArray& groups) {
  int count = 0;
  for (const QJsonValue& group : groups) {
    count += static_cast<int>(group.toObject().value(QStringLiteral("tools")).toArray().size());
  }
  return count;
}

// The design's machines now, the libraries' files when they were read.
void readCutters(const std::shared_ptr<CutterList>& list, const QString& command, const CommandContext& context) {
  const int reading = ++list->reading;
  list->complete = false;
  list->design = QJsonArray();
  list->libraries = QJsonArray();
  try {
    list->design = groupsOf(context.query({{QStringLiteral("query"), QStringLiteral("cam_cutters")},
                                           {QStringLiteral("for"), command},
                                           {QStringLiteral("libraries"), false}}));
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Cutters of %1: the design's not read: %2")
                             .arg(command, logname::text(QString::fromUtf8(e.what())));
  }
  qInfo().noquote() << QStringLiteral("Cutters of %1: %2 in the design").arg(command).arg(toolsIn(list->design));
  const std::weak_ptr<CutterList> kept = list;
  context.readAside({{QStringLiteral("query"), QStringLiteral("cam_cutters")},
                     {QStringLiteral("for"), command},
                     {QStringLiteral("design"), false}},
                    [kept, reading, command](const QJsonValue& answer) {
                      const std::shared_ptr<CutterList> now = kept.lock();
                      if (!now || now->reading != reading) {
                        return; // the panel is closed, or read again since
                      }
                      now->libraries = groupsOf(answer);
                      now->complete = true;
                      qInfo().noquote() << QStringLiteral("Cutters of %1: %2 in the libraries")
                                               .arg(command)
                                               .arg(toolsIn(now->libraries));
                    });
}

void take(const CutterUse& use, const QJsonObject& tool, CommandState& state, const CommandContext& context) {
  use.fill(tool, state, context);
  state.setObject(kOrigin, tool.value(QStringLiteral("cutter")).toObject());
  qInfo().noquote() << QStringLiteral("Cutter chosen for %1: %2").arg(use.command, toolText(tool));
}

} // namespace

QJsonObject cutterOf(const CutterList& list, const QString& key) {
  QJsonObject found;
  eachTool(list, [&found, &key](const QJsonObject&, const QJsonObject& tool) {
    if (found.isEmpty() && keyOf(tool) == key) {
      found = tool;
    }
  });
  return found;
}

QVector<QPair<QString, QString>> cutterChoices(const CutterList& list, const CommandState& state) {
  // In the interface language: the panel shows this list as it is
  // (mitcad#3938); the tools under their own names.
  QVector<QPair<QString, QString>> choices{{kCutterTyped, QCoreApplication::translate("Choice", "Sizes Typed Here")}};
  // The feature's tool while it is not found: the libraries are still read,
  // or it is not in them.
  const QJsonObject origin = state.object(kOrigin);
  if (!origin.isEmpty() && cutterOf(list, text(origin, "key")).isEmpty()) {
    choices.append({text(origin, "key"), text(origin, "name")});
  }
  const double depth = cutDepth(state);
  eachTool(list, [&choices, depth](const QJsonObject& group, const QJsonObject& tool) {
    QString label = QStringLiteral("%1: %2").arg(text(group, "name"), toolText(tool));
    if (tooShort(tool, depth)) {
      label = QObject::tr("%1 (shorter than the cut)").arg(label);
    }
    choices.append({keyOf(tool), label});
  });
  return choices;
}

QVector<ChoicePickerRow> cutterRows(const CutterList& list, const CommandState& state) {
  QVector<ChoicePickerRow> rows;
  const double depth = cutDepth(state);
  eachTool(list, [&rows, depth](const QJsonObject& group, const QJsonObject& tool) {
    ChoicePickerRow row;
    row.value = keyOf(tool);
    row.heading = headingOf(group);
    row.shortLabel = toolText(tool);
    row.tag = tooShort(tool, depth) ? QObject::tr("Shorter than the cut") : QString();
    row.search = row.heading;
    rows.append(row);
  });
  return rows;
}

InputNote cutterNote(const CutterList& list, const CommandState& state, const QString& unit) {
  InputNote note;
  const QJsonObject origin = state.object(kOrigin);
  if (origin.isEmpty()) {
    return note;
  }
  const QString name = text(origin, "name");
  const QJsonObject tool = cutterOf(list, text(origin, "key"));
  if (tool.isEmpty()) {
    if (list.complete) {
      note.notice = QObject::tr("%1 is not among the tools here. The sizes stay as they are.").arg(name);
    }
    return note;
  }
  const QString changed = changedSizes(origin.value(QStringLiteral("sizes")).toObject(),
                                       tool.value(QStringLiteral("cutter")).toObject().value(QStringLiteral("sizes")).toObject(),
                                       unit);
  if (!changed.isEmpty()) {
    note.notice = QObject::tr("%1 now has %2. This feature keeps the sizes it was made with.").arg(name, changed);
    note.actions = {QObject::tr("Take the New Sizes")};
    return note;
  }
  const double depth = cutDepth(state);
  if (tooShort(tool, depth)) {
    note.notice = QObject::tr("%1 is shorter than the cut: its flutes are %2 long, the cut is %3 deep.")
                      .arg(name, lengthToRead(tool.value(QStringLiteral("flute_length")).toDouble(), unit),
                           lengthToRead(depth, unit));
    note.noticeLevel = NoticeLevel::Warning;
  }
  return note;
}

void setCutterLength(CommandState& state, const QString& id, double millimetres, const CommandContext& context) {
  state.setText(id, fieldLengthInUnit(millimetres, context.lengthUnit()));
  state.setValue(id, std::numeric_limits<double>::quiet_NaN());
}

void setCutterAngle(CommandState& state, const QString& id, double degrees) {
  state.setText(id, QStringLiteral("%1 deg").arg(degrees, 0, 'g', 12));
  state.setValue(id, std::numeric_limits<double>::quiet_NaN());
}

void addCutterChoice(CommandDef& def, const CommandContext& context, const QString& before, CutterUse use) {
  const auto list = std::make_shared<CutterList>();
  // A size changed by hand is no longer the tool's.
  for (InputDef& input : def.inputs) {
    if (!use.sizes.contains(input.id)) {
      continue;
    }
    auto own = std::move(input.onChange);
    input.onChange = [own = std::move(own)](CommandState& state, const CommandContext& model) {
      state.setChoice(kCutterInput, kCutterTyped);
      state.setObject(kOrigin, QJsonObject());
      if (own) {
        own(state, model);
      }
    };
  }
  InputDef choice =
      choiceInput(kCutterInput, QObject::tr("Tool"), {}, kCutterTyped)
          .withChoices([list](const CommandState& state) { return cutterChoices(*list, state); })
          .withChoicePicker([list](const CommandState& state) { return cutterRows(*list, state); })
          .withOnChange([list, use](CommandState& state, const CommandContext& model) {
            const QString key = state.choice(kCutterInput);
            if (key == kCutterTyped) {
              state.setObject(kOrigin, QJsonObject());
              return;
            }
            if (const QJsonObject tool = cutterOf(*list, key); !tool.isEmpty()) {
              take(use, tool, state, model);
            }
          })
          .withTooltip(QObject::tr("Copies the sizes of a tool of the design's machines or of your tool libraries"));
  InputDef note = noteInput(
      kNote, [list, &context](const CommandState& state) { return cutterNote(*list, state, context.lengthUnit()); },
      [](int, const CommandState&, const CommandContext&) {});
  note.withNoteEdit([list, use](int, CommandState& state, const CommandContext& model) {
    if (const QJsonObject tool = cutterOf(*list, text(state.object(kOrigin), "key")); !tool.isEmpty()) {
      take(use, tool, state, model);
    }
  });
  if (use.shown) {
    choice.withVisible(use.shown);
    note.withVisible(use.shown);
  }
  const auto at = std::find_if(def.inputs.begin(), def.inputs.end(),
                               [&before](const InputDef& input) { return input.id == before; });
  def.inputs.insert(def.inputs.insert(at, std::move(note)), std::move(choice));

  auto init = std::move(def.init);
  def.init = [list, use, init = std::move(init)](CommandState& state, const CommandContext& model) {
    readCutters(list, use.command, model);
    if (init) {
      init(state, model);
    }
  };
  auto load = std::move(def.load);
  def.load = [list, use, load = std::move(load)](const QJsonObject& feature, CommandState& state,
                                                 const CommandContext& model) {
    load(feature, state, model);
    const QJsonObject origin = feature.value(QStringLiteral("cutter")).toObject();
    state.setObject(kOrigin, origin);
    state.setChoice(kCutterInput, origin.isEmpty() ? kCutterTyped : text(origin, "key"));
    readCutters(list, use.command, model);
  };
  auto build = std::move(def.build);
  def.build = [use, build = std::move(build)](const CommandState& state, const CommandContext& model) {
    Built built = build(state, model);
    const QJsonObject origin = state.object(kOrigin);
    if (built.error.isEmpty() && !built.def.isEmpty() && !origin.isEmpty() && (!use.shown || use.shown(state))) {
      built.def.insert(QStringLiteral("cutter"), origin);
    }
    return built;
  };
  auto reported = std::move(def.previewReported);
  def.previewReported = [reported = std::move(reported)](QJsonObject& report, CommandState& state) {
    const bool changed = reported && reported(report, state);
    const QJsonValue depth = report.value(QStringLiteral("cut_depth"));
    const QJsonObject now = depth.isDouble() ? QJsonObject{{QStringLiteral("mm"), depth}} : QJsonObject();
    if (now == state.object(kDepth)) {
      return changed;
    }
    state.setObject(kDepth, now);
    return true;
  };
  auto ended = std::move(def.ended);
  def.ended = [list, ended = std::move(ended)](bool committed) {
    ++list->reading; // an answer on its way is left
    list->design = QJsonArray();
    list->libraries = QJsonArray();
    if (ended) {
      ended(committed);
    }
  };
}

} // namespace mitcad::cmd
