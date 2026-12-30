// SPDX-License-Identifier: MIT
// Driver Data (mitcad#7998, app/command-notes/simulate-loudspeaker.md,
// "Driver Data"): what makes a component a loudspeaker driver or a passive
// radiator. The values of its data sheet, the rest worked out from them and
// shown in the empty fields, what contradicts named; the faces of its cone;
// the level and impedance measured of it; and a .wdr, .frd or .zma file read,
// its values shown beside the panel's before they are taken. The format and
// what follows from the values are the model's (docs/libraries.md, "Driver
// data").
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "SimulationUnits.hpp"

#include <cmath>
#include <exception>
#include <limits>
#include <memory>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kComponent = QStringLiteral("component");
const QString kKind = QStringLiteral("kind");
const QString kPassive = QStringLiteral("passive_radiator");
const QString kValues = QStringLiteral("values");
const QString kCone = QStringLiteral("cone");
const QString kResponse = QStringLiteral("response");
const QString kImpedanceCurve = QStringLiteral("impedance");
const QString kClosedBack = QStringLiteral("closed_back");
const QString kSource = QStringLiteral("source");
const QString kUsedAbove = QStringLiteral("used_above");
// The state's objects: the component it is of, its block as written, and the
// file read last.
const QString kTarget = QStringLiteral("target");
const QString kBlock = QStringLiteral("block");
const QString kFile = QStringLiteral("file");

[[maybe_unused]] const char* const kDriverChoices[] = {QT_TRANSLATE_NOOP("Choice", "Driver"),
                                                       QT_TRANSLATE_NOOP("Choice", "Passive Radiator")};

// A value of a data sheet: its key in a block and whether a passive radiator
// has it.
struct SheetValue {
  const char* key;
  const char* label;
  bool passive;
  const char* tooltip;
};

// In the order of the model's list (core/model/src/driver_data.rs, VALUES).
const SheetValue kSheet[] = {
    {"re", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Voice Coil Resistance Re (Ω)"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The voice coil's resistance to direct current")},
    {"le", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Voice Coil Inductance Le (mH)"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "It raises the impedance and lowers the level at high frequencies")},
    {"bl", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Force Factor Bl (N/A)"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The motor's force for each ampere, the same as T·m")},
    {"mms", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Moving Mass Mms (g)"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The cone, the coil and the air that moves with them")},
    {"cms", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Suspension Compliance Cms (mm/N)"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "How far a force of one newton moves the cone")},
    {"vas", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Equivalent Volume Vas (L)"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The box of air as soft as the driver's suspension")},
    {"rms", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Mechanical Resistance Rms (kg/s)"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The friction of the suspension")},
    {"fs", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Resonance Frequency Fs (Hz)"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The frequency at which the driver swings by itself, without a box")},
    {"qms", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Mechanical Q Qms"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "How freely it swings with its terminals open")},
    {"qes", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Electrical Q Qes"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "How weakly the motor brakes the swing")},
    {"qts", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Total Q Qts"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Of Qms and Qes together: about 0.4 suits a ported box")},
    {"sd", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Cone Area Sd (cm²)"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The area that moves the air, to the middle of the surround")},
    {"xmax", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Largest Excursion Xmax (mm)"), true,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "How far the cone may move one way from its rest")},
    {"impedance", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Rated Impedance (Ω)"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "What the driver is sold as: 4 or 8, for the filters")},
    {"power", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Rated Power (W)"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "What the voice coil stands for long, for the largest level")},
    {"sensitivity", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Sensitivity (dB)"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "The level at 1\u00a0m for 2.83\u00a0V in a large wall")},
    {"diameter", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Voice Coil Diameter (mm)"), false,
     QT_TRANSLATE_NOOP("mitcad::MainWindow", "Kept with the driver; no result needs it")}};

// A value's field in the panel, apart from the panel's other inputs.
QString fieldOf(const QString& key) { return QStringLiteral("value_") + key; }
QString fieldOf(const char* key) { return fieldOf(QString::fromLatin1(key)); }

QString plainNumber(double value) { return QString::number(value, 'g', 10); }

// A field set from code, evaluated: its text and its value; without a value
// empty.
void put(CommandState& state, const QString& id, const QJsonValue& value) {
  const QString text = value.isDouble() ? plainNumber(value.toDouble()) : QString();
  state.setText(id, text);
  state.setExpression(id, text);
  state.setValue(id, value.isDouble() ? value.toDouble() : std::numeric_limits<double>::quiet_NaN());
}

bool isPassive(const CommandState& state) { return state.choice(kKind) == kPassive; }

QJsonObject curveOf(const CommandState& state, const QString& key) {
  return state.object(kBlock).value(key).toObject();
}

// The block as the panel has it now, without the cone's faces picked in it:
// what the block has that the panel does not show stays.
QJsonObject blockOf(const CommandState& state) {
  QJsonObject block = state.object(kBlock);
  block.insert(kKind, isPassive(state) ? kPassive : QStringLiteral("driver"));
  QJsonObject values = block.value(kValues).toObject();
  for (const SheetValue& value : kSheet) {
    const QString key = QString::fromLatin1(value.key);
    const double typed = state.value(fieldOf(key));
    if (std::isfinite(typed) && (value.passive || !isPassive(state))) {
      values.insert(key, typed);
    } else {
      values.remove(key);
    }
  }
  block.insert(kValues, values);
  for (const QString& key : {kResponse, kImpedanceCurve}) {
    QJsonObject curve = block.value(key).toObject();
    if (curve.isEmpty()) {
      block.remove(key);
      continue;
    }
    const double above = state.value(key + QStringLiteral("_above"));
    if (std::isfinite(above)) {
      curve.insert(kUsedAbove, above);
    } else {
      curve.remove(kUsedAbove);
    }
    block.insert(key, curve);
  }
  if (state.checked(kClosedBack) && !isPassive(state)) {
    block.insert(kClosedBack, true);
  } else {
    block.remove(kClosedBack);
  }
  const QString source = state.text(kSource).trimmed();
  if (source.isEmpty()) {
    block.remove(kSource);
  } else {
    block.insert(kSource, source);
  }
  if (state.checked(QStringLiteral("clear_cone"))) {
    block.remove(kCone);
  }
  return block;
}

// "512 points from 20 Hz to 20 000 Hz, from Woofer.frd".
QString curveText(const QJsonObject& curve) {
  const QJsonArray points = curve.value(QStringLiteral("points")).toArray();
  if (points.isEmpty()) {
    return MainWindow::tr("None");
  }
  const auto hertz = [&points](qsizetype at) {
    return simulate::withUnit(simulate::threeDigits(points.at(at).toArray().at(0).toDouble()), QStringLiteral("Hz"));
  };
  const QString span =
      MainWindow::tr("%n point(s) from %1 to %2", nullptr, static_cast<int>(points.size())).arg(hertz(0), hertz(points.size() - 1));
  const QString file = str(curve, "file");
  return file.isEmpty() ? span : MainWindow::tr("%1, from %2").arg(span, file);
}

} // namespace

CommandDef MainWindow::driverDataCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.driver_data");
  def.name = tr("Driver Data");
  def.icon = QStringLiteral("simulate-driver-data");
  def.tooltip = tr("Makes a component a loudspeaker driver by its data sheet's values");
  def.keywords = {QStringLiteral("loudspeaker"), QStringLiteral("driver"),  QStringLiteral("woofer"),
                  QStringLiteral("tweeter"),     QStringLiteral("fs"),      QStringLiteral("qts"),
                  QStringLiteral("vas"),         QStringLiteral("frd"),     QStringLiteral("zma"),
                  QStringLiteral("wdr"),         QStringLiteral("passive radiator")};
  // What follows from the panel's values: asked once for each block.
  struct Asked {
    QJsonObject block;
    QJsonObject answer;
  };
  const auto asked = std::make_shared<Asked>();
  const auto follows = [this, asked](const CommandState& state) -> const QJsonObject& {
    QJsonObject block = blockOf(state);
    // The curves are long and no value follows from them.
    block.remove(kResponse);
    block.remove(kImpedanceCurve);
    if (asked->answer.isEmpty() || asked->block != block) {
      asked->block = block;
      try {
        asked->answer = queryObject({{QStringLiteral("query"), QStringLiteral("driver_data")},
                                     {QStringLiteral("data"), block}});
      } catch (const std::exception& e) {
        asked->answer = QJsonObject{{QStringLiteral("problem"), modelText(e)}};
      }
    }
    return asked->answer;
  };
  const auto picked = [](const CommandState& state) { return !state.object(kTarget).isEmpty(); };
  // The component's data read into the panel.
  const auto load = [this, asked](CommandState& state, const SelectionItem& item) {
    const QString component = driverComponentOf(item);
    if (component.isEmpty()) {
      return;
    }
    *asked = Asked();
    QJsonObject entry;
    try {
      entry = queryObject({{QStringLiteral("query"), QStringLiteral("driver_data")}, {kComponent, component}});
    } catch (const std::exception&) {
      // Not a driver yet.
    }
    const QJsonObject block = entry.value(QStringLiteral("written")).toObject();
    state.setObject(kTarget, {{kComponent, component}, {QStringLiteral("name"), m_snapshot.componentName(component)}});
    state.setObject(kBlock, block);
    state.setObject(kFile, QJsonObject());
    state.setChoice(kKind, str(block, "kind") == kPassive ? kPassive : QStringLiteral("driver"));
    const QJsonObject values = block.value(kValues).toObject();
    for (const SheetValue& value : kSheet) {
      put(state, fieldOf(value.key), values.value(QLatin1String(value.key)));
    }
    for (const QString& key : {kResponse, kImpedanceCurve}) {
      put(state, key + QStringLiteral("_above"), block.value(key).toObject().value(kUsedAbove));
    }
    state.setChecked(kClosedBack, block.value(kClosedBack).toBool());
    state.setText(kSource, str(block, "source"));
    state.setItems(kCone, Selection());
    state.setChecked(QStringLiteral("clear_cone"), false);
    qInfo().noquote() << QStringLiteral("Driver data panel: %1, %2")
                             .arg(m_snapshot.componentName(component),
                                  block.isEmpty() ? QStringLiteral("none yet")
                                                  : QStringLiteral("%1 values").arg(values.size()));
  };
  def.inputs = {
      selectionInput(kComponent, tr("Component"), SelectKind::Component | SelectKind::Body | SelectKind::Face, 1, 1)
          .withOnPick([load](const SelectionItem& item, CommandState& state,
                             const CommandContext&) { load(state, item); })
          .withOnPickPreselected()
          .withTooltip(tr("The component that is the driver: all of its copies get the same data")),
      choiceInput(kKind, tr("Is a"),
                  {{QStringLiteral("driver"), QStringLiteral("Driver")}, {kPassive, QStringLiteral("Passive Radiator")}},
                  QStringLiteral("driver"))
          .withVisible(picked)
          .withTooltip(tr("A passive radiator is a cone without a motor, moved by the air of the box")),
      // A file read, and what it has beside the panel's values.
      noteInput(QStringLiteral("file_note"),
                [](const CommandState& state) {
                  InputNote note;
                  const QJsonObject file = state.object(kFile);
                  if (file.isEmpty()) {
                    note.text = tr("The values of a data sheet, typed below or read from a file.");
                    note.actions = {tr("Load File…")};
                    return note;
                  }
                  const QString problem = str(file, "problem");
                  if (!problem.isEmpty()) {
                    note.notice = problem;
                    note.noticeLevel = NoticeLevel::Error;
                    note.actions = {tr("Load File…")};
                    return note;
                  }
                  const QString what = str(file, "what");
                  if (what == QLatin1String("values")) {
                    note.text = tr("%1 has these values. Nothing is taken yet.").arg(str(file, "file"));
                    note.table.columns = {tr("In the File"), tr("Now")};
                    for (const QJsonValue& value : file.value(kValues).toArray()) {
                      const QJsonObject own = value.toObject();
                      const double now = state.value(fieldOf(str(own, "key")));
                      NoteTable::Line line;
                      line.name = modelMessage(str(own, "name"));
                      line.cells = {simulate::withUnit(plainNumber(own.value(QStringLiteral("value")).toDouble()),
                                                       str(own, "unit")),
                                    std::isfinite(now) ? simulate::withUnit(plainNumber(now), str(own, "unit"))
                                                       : QStringLiteral("–")};
                      note.table.lines.push_back(line);
                    }
                    QStringList others;
                    for (const QJsonValue& value : file.value(QStringLiteral("others")).toArray()) {
                      others << str(value.toObject(), "key");
                    }
                    if (!others.isEmpty()) {
                      note.text += QLatin1Char('\n') +
                                   tr("MitCad has no use for its %1.").arg(others.join(QStringLiteral(", ")));
                    }
                    note.text += QLatin1Char('\n') +
                                 tr("A sensitivity is taken as given for 2.83\u00a0V, also where the file means 1\u00a0W.");
                  } else {
                    const QJsonObject curve = file.value(QStringLiteral("changes")).toObject().value(what).toObject();
                    note.text = (what == kResponse ? tr("%1 has a measured level: %2.") : tr("%1 has a measured impedance: %2."))
                                    .arg(str(file, "file"), curveText(curve));
                  }
                  note.actions = {tr("Take It"), tr("Leave It")};
                  return note;
                },
                nullptr)
          .withNoteEdit([this](int action, CommandState& state, const CommandContext&) {
            const QJsonObject file = state.object(kFile);
            const bool offers = !file.isEmpty() && str(file, "problem").isEmpty();
            if (offers) {
              state.setObject(kFile, QJsonObject());
              if (action != 0) {
                return;
              }
              const QJsonObject changes = file.value(QStringLiteral("changes")).toObject();
              const QJsonObject values = changes.value(kValues).toObject();
              for (auto it = values.begin(); it != values.end(); ++it) {
                put(state, fieldOf(it.key()), it.value());
              }
              QJsonObject block = state.object(kBlock);
              for (const QString& key : {kResponse, kImpedanceCurve}) {
                if (changes.contains(key)) {
                  block.insert(key, changes.value(key));
                }
              }
              state.setObject(kBlock, block);
              if (changes.value(kSource).isString()) {
                state.setText(kSource, changes.value(kSource).toString());
              }
              qInfo().noquote() << QStringLiteral("Driver file taken: %1").arg(str(file, "what"));
              return;
            }
            const QString path = dialogOpenFileName(
                this, tr("Load Driver File"), dialogFolder(DialogGroup::Import),
                tr("Driver files (*.wdr *.frd *.zma);;Driver values (*.wdr);;Measured level (*.frd);;"
                   "Measured impedance (*.zma);;All files (*)"));
            if (path.isEmpty()) {
              return;
            }
            rememberDialogFolder(DialogGroup::Import, path);
            QJsonObject read;
            try {
              read = queryObject({{QStringLiteral("query"), QStringLiteral("driver_file")}, {QStringLiteral("path"), path}});
              qInfo().noquote() << QStringLiteral("Driver file read: %1").arg(str(read, "what"));
            } catch (const std::exception& e) {
              read = QJsonObject{{QStringLiteral("problem"), errorText(e)}};
              qInfo().noquote() << QStringLiteral("Driver file refused: %1").arg(logname::text(modelText(e)));
            }
            state.setObject(kFile, read);
          })
          .withVisible(picked),
  };
  def.inputs.push_back(
      checkInput(kClosedBack, tr("Closed at the Back"))
          .withVisible([picked](const CommandState& state) { return picked(state) && !isPassive(state); })
          .withTooltip(tr("A dome tweeter or a midrange with its own chamber: the box's air does not meet it")));
  for (const SheetValue& value : kSheet) {
    const QString key = QString::fromLatin1(value.key);
    def.inputs.push_back(valueInput(fieldOf(key), tr(value.label), ValueKind::Unitless, QString())
                             .withAutoFromModel([follows, key](const CommandState& state, const CommandContext&) {
                               for (const QJsonValue& entry :
                                    follows(state).value(QStringLiteral("derived")).toArray()) {
                                 if (str(entry.toObject(), "key") == key) {
                                   return simulate::threeDigits(
                                       entry.toObject().value(QStringLiteral("value")).toDouble());
                                 }
                               }
                               return QString();
                             })
                             .withAutoSource([](const CommandState&, const CommandContext&) {
                               return tr("Worked out from the other values");
                             })
                             .withVisible([passive = value.passive, picked](const CommandState& state) {
                               return picked(state) && (passive || !isPassive(state));
                             })
                             .withoutMakeDefault()
                             .withTooltip(tr(value.tooltip)));
  }
  def.inputs.push_back(noteInput(QStringLiteral("values_note"),
                                 [follows](const CommandState& state) {
                                   InputNote note;
                                   const QJsonObject& answer = follows(state);
                                   QStringList said;
                                   for (const QJsonValue& value :
                                        answer.value(QStringLiteral("contradictions")).toArray()) {
                                     said << modelMessage(str(value.toObject(), "text"));
                                   }
                                   const QString problem = str(answer, "problem");
                                   const QString missing = str(answer, "missing");
                                   if (!problem.isEmpty()) {
                                     said = QStringList{modelMessage(problem)};
                                   } else if (!missing.isEmpty()) {
                                     said << modelMessage(missing);
                                   }
                                   note.notice = said.join(QLatin1Char('\n'));
                                   note.noticeLevel = problem.isEmpty() ? NoticeLevel::Warning : NoticeLevel::Error;
                                   if (said.isEmpty()) {
                                     note.text = tr("The values agree with each other. An empty field shows what "
                                                    "follows from the others.");
                                   }
                                   return note;
                                 },
                                 nullptr)
                           .withVisible(picked));
  def.inputs.push_back(selectionInput(kCone, tr("Cone's Faces"), SelectKind::Face, 0, 0)
                           .withVisible(picked)
                           .withHeading(tr("Cone"))
                           .withTooltip(tr("The faces in front that move: the cone, the dust cap and the surround")));
  def.inputs.push_back(noteInput(QStringLiteral("cone_note"),
                                 [](const CommandState& state) {
                                   InputNote note;
                                   const int kept =
                                       static_cast<int>(state.object(kBlock).value(kCone).toArray().size());
                                   note.text = kept > 0 ? tr("%n face(s) are kept. Picked ones take their place.", nullptr, kept)
                                                        : tr("The study needs the cone's faces: they tell where the "
                                                             "sound starts and which side is the front.");
                                   note.text += QLatin1Char('\n') +
                                                tr("A cone counts as rigid up to the frequency where its circumference "
                                                   "is two wavelengths. Above it use a measured level.");
                                   return note;
                                 },
                                 nullptr)
                           .withVisible(picked));
  def.inputs.push_back(checkInput(QStringLiteral("clear_cone"), tr("Clear Cone's Faces"))
                           .withVisible([picked](const CommandState& state) {
                             return picked(state) && !state.object(kBlock).value(kCone).toArray().isEmpty();
                           })
                           .withTooltip(tr("Takes the kept faces off the driver")));
  const auto measured = [&def, picked](const QString& key, const QString& label, const QString& heading,
                                       const QString& tooltip) {
    const auto has = [picked, key](const CommandState& state) { return picked(state) && !curveOf(state, key).isEmpty(); };
    InputDef note = noteInput(
                        key + QStringLiteral("_note"),
                        [key](const CommandState& state) {
                          InputNote own;
                          const QJsonObject curve = curveOf(state, key);
                          own.text = curveText(curve);
                          if (!curve.isEmpty()) {
                            own.actions = {MainWindow::tr("Remove")};
                          }
                          return own;
                        },
                        nullptr, label)
                        .withNoteEdit([key](int, CommandState& state, const CommandContext&) {
                          QJsonObject block = state.object(kBlock);
                          block.remove(key);
                          state.setObject(kBlock, block);
                        })
                        .withVisible(picked)
                        .withTooltip(tooltip);
    if (!heading.isEmpty()) {
      note = note.withHeading(heading);
    }
    def.inputs.push_back(note);
    def.inputs.push_back(valueInput(key + QStringLiteral("_above"), MainWindow::tr("Used Above (Hz)"),
                                    ValueKind::Unitless, QString())
                             .withAuto([](const CommandState&, const CommandContext&) {
                               return MainWindow::tr("only compared");
                             })
                             .withVisible(has)
                             .withoutMakeDefault()
                             .withTooltip(MainWindow::tr(
                                 "From here on it takes the calculated one's place; empty: drawn beside the results")));
  };
  measured(kResponse, tr("Level"), tr("Measured curves"),
           tr("The level and phase in a large wall at 1\u00a0m for 2.83\u00a0V, from a .frd file"));
  measured(kImpedanceCurve, tr("Impedance"), QString(),
           tr("The impedance and its phase without a box, from a .zma file"));
  def.inputs.push_back(textInput(kSource, tr("Source"))
                           .withVisible(picked)
                           .withTooltip(tr("Where the values are from: a data sheet and its date, or a measurement")));
  def.inputs.push_back(noteInput(QStringLiteral("remove_note"),
                                 [](const CommandState&) {
                                   InputNote note;
                                   note.actions = {tr("Remove Driver Data")};
                                   return note;
                                 },
                                 [this](int, const CommandState& state, const CommandContext&) {
                                   const QJsonObject target = state.object(kTarget);
                                   const bool done = runModelCommand(
                                       {{QStringLiteral("cmd"), QStringLiteral("remove_driver_data")},
                                        {kComponent, target.value(kComponent)}});
                                   qInfo().noquote() << QStringLiteral("Driver data of %1 %2")
                                                            .arg(str(target, "name"),
                                                                 done ? QStringLiteral("removed")
                                                                      : QStringLiteral("not removed"));
                                   if (done) {
                                     showStatus(tr("%1 is no driver any more.").arg(str(target, "name")),
                                                NoticeLevel::Success);
                                   }
                                 })
                           .withVisible([picked](const CommandState& state) {
                             return picked(state) && state.object(kBlock).contains(kValues);
                           }));
  // After Remove Driver Data and Undo: the block is the component's again,
  // unless the panel has changes of its own.
  def.modelChanged = [this, load](CommandState& state, const CommandContext&) {
    const QString component = str(state.object(kTarget), "component");
    if (component.isEmpty()) {
      return;
    }
    bool has = true;
    try {
      static_cast<void>(
          queryObject({{QStringLiteral("query"), QStringLiteral("driver_data")}, {kComponent, component}}));
    } catch (const std::exception&) {
      has = false;
    }
    if (!has && state.object(kBlock).contains(kValues)) {
      load(state, SelectionItem{SelectKind::Component, component, QString(), QString()});
    }
  };
  def.build = [follows](const CommandState& state, const CommandContext&) -> Built {
    if (state.object(kTarget).isEmpty()) {
      return Built::asking(tr("Pick the component that is the driver."), kComponent);
    }
    const QString problem = str(follows(state), "problem");
    return problem.isEmpty() ? Built::of(QJsonObject()) : Built::failure(modelMessage(problem));
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QJsonObject target = state.object(kTarget);
    const QString name = str(target, "name");
    QJsonArray commands{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_driver_data")},
                                    {kComponent, target.value(kComponent)},
                                    {QStringLiteral("data"), blockOf(state)}}};
    const Selection& cone = state.items(kCone);
    if (!cone.isEmpty()) {
      QJsonArray faces;
      for (const SelectionItem& item : cone) {
        faces.append(QJsonObject{{QStringLiteral("body"), item.owner},
                                 {QStringLiteral("face"), item.name},
                                 {QStringLiteral("occurrence"), item.occurrence}});
      }
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_driver_cone")},
                                  {kComponent, target.value(kComponent)},
                                  {QStringLiteral("faces"), faces}});
    }
    const bool done = runModelCommands(commands, tr("Driver Data of %1").arg(name));
    qInfo().noquote() << QStringLiteral("Driver data of %1 %2")
                             .arg(name, done ? QStringLiteral("set, %1 cone faces picked").arg(cone.size())
                                             : QStringLiteral("refused: %1").arg(logname::text(m_lastError)));
    return done;
  };
  return def;
}

} // namespace mitcad
