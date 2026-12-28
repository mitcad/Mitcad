// SPDX-License-Identifier: MIT
#include "CamThreadMillPanel.hpp"

#include "CamMessages.hpp"
#include "commands/CommandSupport.hpp"
#include "framework/UserText.hpp"

#include <cmath>
#include <exception>
#include <limits>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QPair>
#include <QVector>

namespace mitcad::cam {
namespace {

using Choices = QVector<QPair<QString, QString>>;

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

// Where the thread comes from: the picks' own in the design, typed, or a
// standard's name.
const QString kOwn = QStringLiteral("own");
const QString kTyped = QStringLiteral("typed");
const QString kAuto = QStringLiteral("auto");
const QString kThreads = QStringLiteral("threads");

QString chosen(const CommandState& state, const char* id, const QString& none) {
  const QString choice = state.choice(QLatin1String(id));
  return choice.isEmpty() ? none : choice;
}

QString thread(const CommandState& state) { return chosen(state, "thread_standard", kOwn); }

bool typed(const CommandState& state) { return thread(state) == kTyped; }

bool standard(const CommandState& state) { return thread(state) != kOwn && !typed(state); }

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// The thread table's straight standards.
Choices standards(const CommandState& state) {
  Choices choices{qMakePair(kOwn, QCoreApplication::translate("Choice", "The Hole's Own")),
                  qMakePair(kTyped, QCoreApplication::translate("Choice", "Diameter and Pitch"))};
  for (const QJsonValue& value : state.object(kThreads).value(QStringLiteral("standards")).toArray()) {
    const QString name = text(value.toObject(), "standard");
    // Taper pipe threads are not milled yet; a size of one's own is typed.
    if (name != QStringLiteral("custom") && name != QStringLiteral("npt") && name != QStringLiteral("iso_taper")) {
      choices.append(qMakePair(name, text(value.toObject(), "title")));
    }
  }
  return choices;
}

Choices sizes(const CommandState& state) {
  Choices choices;
  const QString name = thread(state);
  for (const QJsonValue& value : state.object(kThreads).value(QStringLiteral("standards")).toArray()) {
    if (text(value.toObject(), "standard") != name) {
      continue;
    }
    for (const QJsonValue& size : value.toObject().value(QStringLiteral("sizes")).toArray()) {
      for (const QJsonValue& designation : size.toObject().value(QStringLiteral("designations")).toArray()) {
        choices.append(qMakePair(designation.toString(), designation.toString()));
      }
    }
  }
  return choices;
}

// Under Thread: which thread the picks have, as it is cut.
QString threadNote(const QJsonObject& name, const QJsonObject& crest, const CommandContext& context) {
  if (name.isEmpty()) {
    return {};
  }
  const QString from = cmd::lengthText(crest.value(QStringLiteral("value")).toDouble(), context);
  const bool left = name.value(QStringLiteral("left_hand")).toBool();
  const QString size = text(name, "value");
  if (name.value(QStringLiteral("inside")).toBool()) {
    return left ? tr("%1, left hand, in a hole of %2").arg(size, from) : tr("%1 in a hole of %2").arg(size, from);
  }
  return left ? tr("%1, left hand, on a diameter of %2").arg(size, from) : tr("%1 on a diameter of %2").arg(size, from);
}

// An empty number's Auto text and where it comes from.
QString autoLength(const ThreadAuto& worked, const char* key, const CommandState& state, const CommandContext& context) {
  const QJsonValue value = worked(key, state, context).value(QStringLiteral("value"));
  return value.isDouble() ? cmd::lengthText(value.toDouble(), context) : QString();
}

int whole(const CommandState& state, const char* id) {
  return static_cast<int>(std::lround(state.value(QLatin1String(id))));
}

// The picks' own thread in place of what the panel has.
void takeModelThread(CommandState& state) {
  state.setChoice(QStringLiteral("thread_standard"), kOwn);
  state.setChoice(QStringLiteral("thread_size"), QString());
  state.setChoice(QStringLiteral("thread_hand"), kAuto);
  for (const char* id : {"thread_diameter", "thread_pitch", "thread_starts", "thread_depth"}) {
    state.setText(QLatin1String(id), QString());
    state.setExpression(QLatin1String(id), QString());
    state.setValue(QLatin1String(id), std::numeric_limits<double>::quiet_NaN());
  }
  qInfo().noquote() << QStringLiteral("CAM Thread Milling takes the model's thread");
}

} // namespace

InputNote threadDiffersNote(const QJsonObject& notice, const QString& unit) {
  InputNote note;
  const QString message = notice.value(QStringLiteral("message")).toString();
  if (message.isEmpty()) {
    return note;
  }
  note.notice = camMessage(userText(message), unit);
  note.noticeLevel = NoticeLevel::Warning;
  if (notice.contains(QStringLiteral("changes"))) {
    note.actions << tr("Use the Model's Thread");
  }
  return note;
}

void appendThreadRows(QVector<InputDef>& inputs, const ThreadAuto& worked, const ThreadNotice& differs,
                      const std::function<QString()>& unit) {
  InputDef from = choiceInput(QStringLiteral("thread_standard"), tr("Thread"), {}, kOwn)
                      .withChoices(standards)
                      .withOnChange([](CommandState& state, const CommandContext&) {
                        const Choices choices = sizes(state);
                        state.setChoice(QStringLiteral("thread_size"),
                                        choices.isEmpty() ? QString() : choices.first().first);
                      })
                      .withTooltip(tr("The thread the design has on the picked holes or bosses, a standard's size, or "
                                      "a diameter and pitch"))
                      .withRowNote([worked](const CommandState& state, const CommandContext& context) {
                        return threadNote(worked("thread_name", state, context), worked("thread_crest", state, context),
                                          context);
                      });
  from.autoFromModel = true; // its note, read while the model is idle
  inputs.append(from);
  inputs.append(choiceInput(QStringLiteral("thread_size"), tr("Size"), {}, QString())
                    .withChoices(sizes)
                    .withVisible(standard)
                    .withTooltip(tr("The thread's size")));
  inputs.append(valueInput(QStringLiteral("thread_diameter"), tr("Thread Diameter"), ValueKind::Length, QString())
                    .withVisible(typed)
                    .withTooltip(tr("The major diameter: 10 for M10")));
  inputs.append(valueInput(QStringLiteral("thread_pitch"), tr("Pitch"), ValueKind::Length, QString())
                    .withVisible(typed)
                    .withTooltip(tr("From one thread to the next")));
  inputs.append(valueInput(QStringLiteral("thread_starts"), tr("Starts"), ValueKind::Unitless, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("1"); })
                    .withVisible(typed)
                    .withTooltip(tr("How many threads run beside each other")));
  // Another thread than the model's (mitcad#7221): the user's stays until
  // the button is clicked.
  InputDef other = noteInput(
                       QStringLiteral("thread_differs"),
                       [differs, unit](const CommandState& state) { return threadDiffersNote(differs(state), unit()); },
                       nullptr)
                       .withNoteEdit([](int, CommandState& state, const CommandContext&) { takeModelThread(state); });
  other.autoFromModel = true; // drawn again with what the model says
  inputs.append(other);
  inputs.append(choiceInput(QStringLiteral("thread_side"), tr("Side"),
                            {{QStringLiteral("auto"), QStringLiteral("Auto")},
                             {QStringLiteral("inside"), QStringLiteral("Inside")},
                             {QStringLiteral("outside"), QStringLiteral("Outside")}},
                            kAuto)
                    .withTooltip(tr("In a hole or round a boss; Auto: as the picked wall is")));
  inputs.append(choiceInput(QStringLiteral("thread_hand"), tr("Hand"),
                            {{QStringLiteral("auto"), QStringLiteral("Auto")},
                             {QStringLiteral("right"), QStringLiteral("Right")},
                             {QStringLiteral("left"), QStringLiteral("Left")}},
                            kAuto)
                    .withTooltip(tr("Which way the thread winds; Auto: the design's own, else right")));
}

void appendThreadDepthRows(QVector<InputDef>& inputs, const ThreadAuto& worked) {
  inputs.append(valueInput(QStringLiteral("thread_tip_radius"), tr("Insert Tip Radius"), ValueKind::Length, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return tr("The tool's"); })
                    .withTooltip(tr("The tip radius of a partial-profile cutter for many pitches, which goes deeper; "
                                    "empty: the tool's")));
  inputs.append(valueInput(QStringLiteral("thread_depth"), tr("Thread Depth"), ValueKind::Length, QString())
                    .withAutoFromModel([worked](const CommandState& state, const CommandContext& context) {
                      return autoLength(worked, "thread_depth", state, context);
                    })
                    .withAutoSource([](const CommandState& state, const CommandContext&) {
                      return state.text(QStringLiteral("thread_depth")).trimmed().isEmpty()
                                 ? tr("Auto: from the thread and the cutter's tip")
                                 : QString();
                    })
                    .withTooltip(tr("How deep the thread is cut on its radius; empty: from the thread and the tip "
                                    "radius")));
  inputs.append(valueInput(QStringLiteral("thread_passes"), tr("Number of Passes"), ValueKind::Unitless, QString())
                    .withAutoFromModel([worked](const CommandState& state, const CommandContext& context) {
                      const QJsonValue value = worked("thread_passes", state, context).value(QStringLiteral("value"));
                      return value.isDouble() ? QString::number(value.toInt()) : QString();
                    })
                    .withAutoSource([worked](const CommandState& state, const CommandContext& context) {
                      const QJsonObject passes = worked("thread_passes", state, context);
                      const QJsonValue each = passes.value(QStringLiteral("each"));
                      if (!state.text(QStringLiteral("thread_passes")).trimmed().isEmpty() || !each.isDouble()) {
                        return QString();
                      }
                      return tr("Auto: about %1 each, for the stock's material and the tool")
                          .arg(cmd::lengthText(each.toDouble(), context));
                    })
                    .withTooltip(tr("How many times round at growing depth; empty: by the stock's material and the "
                                    "tool's diameter")));
  inputs.append(choiceInput(QStringLiteral("thread_schedule"), tr("Depth per Pass"),
                            {{QStringLiteral("equal"), QStringLiteral("Equal")},
                             {QStringLiteral("area"), QStringLiteral("Decreasing")}},
                            QStringLiteral("equal"))
                    .withTooltip(tr("Equal: every pass as deep. Decreasing: each less deep, cutting as much")));
  inputs.append(valueInput(QStringLiteral("thread_spring_passes"), tr("Spring Passes"), ValueKind::Unitless, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return tr("None"); })
                    .withTooltip(tr("How many times more the thread is cut at its full depth")));
  inputs.append(valueInput(QStringLiteral("thread_break_through"), tr("Break-Through Depth"), ValueKind::Length, QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return tr("One pitch"); })
                    .withTooltip(tr("How far the thread goes on past the end of a through hole; empty: one pitch")));
  inputs.append(checkInput(QStringLiteral("thread_already_drilled"), tr("Already Drilled"))
                    .withTooltip(tr("The holes, or the room round the bosses, are cut before this setup")));
}

void prepareThreadRows(CommandState& state, const CommandContext& context) {
  static QJsonObject table;
  if (table.isEmpty()) {
    try {
      table = context.queryObject({{QStringLiteral("query"), QStringLiteral("thread_sizes")}});
    } catch (const std::exception&) {
    }
  }
  state.setObject(kThreads, table);
}

void threadFields(const CommandState& state, const ThreadLength& length, QJsonObject& kind, QString* why,
                  QString* input) {
  const auto refuse = [why, input](const QString& text, const char* id) {
    if (why->isEmpty()) {
      *why = text;
      *input = QString::fromLatin1(id);
    }
  };
  // A whole number from `least` to `most`; nothing when empty.
  const auto count = [&](const char* id, const char* key, int least, int most, const QString& words) {
    if (state.text(QLatin1String(id)).trimmed().isEmpty()) {
      return;
    }
    const double value = state.value(QLatin1String(id));
    if (!std::isfinite(value) || value < least || value > most) {
      refuse(words, id);
    } else if (whole(state, id) > 0) {
      kind.insert(QLatin1String(key), whole(state, id));
    }
  };
  const auto more = [&](const char* id, const char* key, const QString& label, bool zero) {
    const QJsonValue value = length(id, label);
    if (value.isNull()) {
      return;
    }
    const double number = state.value(QLatin1String(id));
    if (zero ? number < 0.0 : number <= 0.0) {
      refuse(zero ? tr("%1 must be zero or more.").arg(label) : tr("%1 must be more than 0.").arg(label), id);
    }
    kind.insert(QLatin1String(key), value);
  };
  if (standard(state)) {
    const QString size = state.choice(QStringLiteral("thread_size"));
    if (size.isEmpty()) {
      refuse(tr("Choose the thread's Size."), "thread_size");
    }
    kind.insert(QStringLiteral("thread"),
                QJsonObject{{QStringLiteral("standard"), thread(state)}, {QStringLiteral("designation"), size}});
  } else if (typed(state)) {
    for (const char* id : {"thread_diameter", "thread_pitch"}) {
      if (state.text(QLatin1String(id)).trimmed().isEmpty()) {
        refuse(tr("Give the thread's Diameter and its Pitch."), id);
      }
    }
    more("thread_diameter", "diameter", tr("Thread Diameter"), false);
    more("thread_pitch", "pitch", tr("Pitch"), false);
    count("thread_starts", "starts", 1, 20, tr("Starts is a number from 1 to 20."));
  }
  const QString side = chosen(state, "thread_side", kAuto);
  if (side != kAuto) {
    kind.insert(QStringLiteral("side"), side);
  }
  const QString hand = chosen(state, "thread_hand", kAuto);
  if (hand != kAuto) {
    kind.insert(QStringLiteral("left_hand"), hand == QStringLiteral("left"));
  }
  more("thread_tip_radius", "tip_radius", tr("Insert Tip Radius"), true);
  more("thread_depth", "depth", tr("Thread Depth"), false);
  count("thread_passes", "passes", 1, 50, tr("Number of Passes is a number from 1 to 50."));
  count("thread_spring_passes", "spring_passes", 0, 50, tr("Spring Passes is a number from 0 to 50."));
  if (state.choice(QStringLiteral("thread_schedule")) == QStringLiteral("area")) {
    kind.insert(QStringLiteral("constant_area"), true);
  }
  more("thread_break_through", "break_through", tr("Break-Through Depth"), true);
  if (state.checked(QStringLiteral("thread_already_drilled"))) {
    kind.insert(QStringLiteral("already_drilled"), true);
  }
}

void loadThread(CommandState& state, const QJsonObject& kind,
                const std::function<void(const char* id, const QJsonValue& value)>& load) {
  const QJsonObject table = kind.value(QStringLiteral("thread")).toObject();
  const bool own = table.isEmpty() && !kind.contains(QStringLiteral("diameter"));
  state.setChoice(QStringLiteral("thread_standard"), own ? kOwn : table.isEmpty() ? kTyped : text(table, "standard"));
  state.setChoice(QStringLiteral("thread_size"), text(table, "designation"));
  load("thread_diameter", kind.value(QStringLiteral("diameter")));
  load("thread_pitch", kind.value(QStringLiteral("pitch")));
  const QString side = text(kind, "side");
  state.setChoice(QStringLiteral("thread_side"), side.isEmpty() ? kAuto : side);
  const QJsonValue left = kind.value(QStringLiteral("left_hand"));
  state.setChoice(QStringLiteral("thread_hand"), !left.isBool()  ? kAuto
                                                 : left.toBool() ? QStringLiteral("left")
                                                                 : QStringLiteral("right"));
  load("thread_tip_radius", kind.value(QStringLiteral("tip_radius")));
  load("thread_depth", kind.value(QStringLiteral("depth")));
  for (const auto& [id, key] : {std::pair{"thread_starts", "starts"}, std::pair{"thread_passes", "passes"},
                                std::pair{"thread_spring_passes", "spring_passes"}}) {
    const int number = kind.value(QLatin1String(key)).toInt();
    state.setText(QLatin1String(id), number > 0 ? QString::number(number) : QString());
  }
  state.setChoice(QStringLiteral("thread_schedule"), kind.value(QStringLiteral("constant_area")).toBool()
                                                         ? QStringLiteral("area")
                                                         : QStringLiteral("equal"));
  load("thread_break_through", kind.value(QStringLiteral("break_through")));
  state.setChecked(QStringLiteral("thread_already_drilled"), kind.value(QStringLiteral("already_drilled")).toBool());
}

} // namespace mitcad::cam
