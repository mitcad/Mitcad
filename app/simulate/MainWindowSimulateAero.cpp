// SPDX-License-Identifier: MIT
// The aircraft of an aerodynamics study in the Simulate workspace
// (mitcad#6073, app/COMMANDS.md "The Simulate workspace: Aircraft"):
// Surfaces (the wing, tailplane, fin and fuselage by their bodies or, for the
// first three, by a wing of the design they are linked to (mitcad#7785), and
// what was read off them, each section's chord and twist to correct), Control
// Surfaces, Mass and Balance and Flight Conditions. Every panel shows the
// value MitCad found in an empty field; a typed one is the study's own. OK
// writes the study's `aerodynamics` object back whole, in one undo step.
// The results are in MainWindowSimulateAeroResults.cpp, the flight in
// MainWindowSimulateFlight.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "AircraftLink.hpp"
#include "AircraftSections.hpp"
#include "FlowStudy.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <iterator>
#include <memory>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kAircraftChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Usual"),   QT_TRANSLATE_NOOP("Choice", "Trained model"),
    QT_TRANSLATE_NOOP("Choice", "Estimate"), QT_TRANSLATE_NOOP("Choice", "Found from the bodies"),
    QT_TRANSLATE_NOOP("Choice", "Custom"),  QT_TRANSLATE_NOOP("Choice", "None"),
    QT_TRANSLATE_NOOP("Choice", "A wing that is gone")};

// The parts of the aircraft Surfaces takes, each by its bodies.
struct AircraftPart {
  const char* id;   // the input's, and the surface's role
  const char* name; // a new surface's
};
constexpr AircraftPart kSurfaceParts[] = {{"wing", "Wing"}, {"tailplane", "Tailplane"}, {"fin", "Fin"}};

// The kinds of control surfaces, each with the name of a new one and the
// role of the surface it is usually on.
struct ControlPart {
  const char* kind;
  const char* name;
  const char* on;
};
constexpr ControlPart kControlParts[] = {
    {"elevator", "Elevator", "tailplane"},
    {"aileron", "Ailerons", "wing"},
    {"rudder", "Rudder", "fin"},
    {"flap", "Flaps", "wing"}};

const QString kUsual = QStringLiteral("");
const QString kFound = QStringLiteral("");
const QString kCustom = QStringLiteral("custom");

QString numberText(double value) { return QString::number(value, 'g', 12); }

QString shownNumber(double value, int decimals) { return simulate::localNumber(value, decimals); }

bool typedNumber(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

// A study's bodies as a panel's picks, and back.
Selection picksOf(const QJsonArray& bodies) {
  Selection picks;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    picks.append(SelectionItem{SelectKind::Body, str(body, "body"), QString(), QString(), str(body, "occurrence")});
  }
  return picks;
}

QJsonArray bodiesOf(const Selection& picks) {
  QJsonArray bodies;
  for (const SelectionItem& item : picks) {
    QJsonObject body{{QStringLiteral("body"), item.owner}};
    if (!item.occurrence.isEmpty()) {
      body.insert(QStringLiteral("occurrence"), item.occurrence);
    }
    if (!bodies.contains(body)) {
      bodies.append(body);
    }
  }
  return bodies;
}

QJsonObject firstWith(const QJsonArray& list, const char* key, const QString& value) {
  for (const QJsonValue& entry : list) {
    if (str(entry.toObject(), key) == value) {
      return entry.toObject();
    }
  }
  return QJsonObject();
}

// `list` with `item` in place of the first entry whose `key` is `value`, at
// the end without one; an empty item takes that entry out.
QJsonArray replacedFirst(const QJsonArray& list, const char* key, const QString& value, const QJsonObject& item) {
  QJsonArray result;
  bool placed = false;
  for (const QJsonValue& entry : list) {
    if (!placed && str(entry.toObject(), key) == value) {
      placed = true;
      if (!item.isEmpty()) {
        result.append(item);
      }
    } else {
      result.append(entry);
    }
  }
  if (!placed && !item.isEmpty()) {
    result.append(item);
  }
  return result;
}

QJsonObject aircraftOf(const QJsonObject& study) { return study.value(QStringLiteral("aerodynamics")).toObject(); }

// The place of a station from the root (0) to the tip (1) as its choice's
// key, one for each percent of a thousand.
QString stationKey(double at) { return QString::number(at, 'f', 4); }

// A design direction's choices, and its vector's choice.
Choices directionChoices() {
  return {{kFound, QStringLiteral("Found from the bodies")},
          {QStringLiteral("x"), QStringLiteral("+X")},
          {QStringLiteral("-x"), QStringLiteral("−X")},
          {QStringLiteral("y"), QStringLiteral("+Y")},
          {QStringLiteral("-y"), QStringLiteral("−Y")},
          {QStringLiteral("z"), QStringLiteral("+Z")},
          {QStringLiteral("-z"), QStringLiteral("−Z")},
          {kCustom, QStringLiteral("Custom")}};
}

QString directionChoice(const QJsonValue& value) {
  const QJsonArray direction = value.toArray();
  if (direction.size() != 3) {
    return kFound;
  }
  const char* const names[] = {"x", "y", "z"};
  for (int k = 0; k < 3; ++k) {
    const double others =
        std::abs(direction.at((k + 1) % 3).toDouble()) + std::abs(direction.at((k + 2) % 3).toDouble());
    const double along = direction.at(k).toDouble();
    if (others < 1e-9 && along != 0.0) {
      return (along < 0.0 ? QStringLiteral("-") : QString()) + QLatin1String(names[k]);
    }
  }
  return kCustom;
}

QJsonArray directionVector(const QString& choice) {
  const double sign = choice.startsWith(QLatin1Char('-')) ? -1.0 : 1.0;
  const QChar axis = choice.back();
  return {axis == QLatin1Char('x') ? sign : 0.0, axis == QLatin1Char('y') ? sign : 0.0,
          axis == QLatin1Char('z') ? sign : 0.0};
}

// The values typed over the read ones, by surface and station, while the
// Surfaces panel is open.
struct TypedStation {
  QString chordText;
  QString twistText;
  double chord = 0.0;
  double twist = 0.0;
  bool hasChord = false;
  bool hasTwist = false;
};
using TypedStations = QHash<QString, QHash<QString, TypedStation>>;

QJsonObject stationOf(const QJsonObject& read, const QString& surface, const QString& key) {
  const QJsonObject found = firstWith(read.value(QStringLiteral("surfaces")).toArray(), "name", surface);
  for (const QJsonValue& value : found.value(QStringLiteral("stations")).toArray()) {
    if (stationKey(value.toObject().value(QStringLiteral("at")).toDouble()) == key) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// The features of the design with their types, for the wings a surface can be
// linked to; none when the model does not answer.
QJsonObject featuresOf(const CommandContext& context) {
  try {
    const QJsonObject timeline = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    return {{QStringLiteral("features"), timeline.value(QStringLiteral("features"))}};
  } catch (const std::exception&) {
    return QJsonObject();
  }
}

QJsonArray designFeatures(const CommandState& state) {
  return state.object(QStringLiteral("design")).value(QStringLiteral("features")).toArray();
}

QString linkInput(const QString& part) { return part + QStringLiteral("_wing"); }
QString linkControlsInput(const QString& part) { return part + QStringLiteral("_wing_controls"); }

// The link of a part as the panel has it, to compare with the study's.
QJsonObject linkPicked(const CommandState& state, const QString& part) {
  const QString feature = state.choice(linkInput(part));
  if (feature.isEmpty()) {
    return QJsonObject();
  }
  return {{QStringLiteral("feature"), feature},
          {QStringLiteral("controls"), state.checked(linkControlsInput(part))}};
}

// Whether a surface of the study is linked to a wing.
bool anyLinked(const QJsonObject& aircraft) {
  const QJsonArray surfaces = aircraft.value(QStringLiteral("surfaces")).toArray();
  return std::any_of(surfaces.begin(), surfaces.end(), [](const QJsonValue& surface) {
    return !simulate::linkedFeature(surface.toObject()).isEmpty();
  });
}

// Whether the surface a control surface of this kind is on is linked.
bool linkedOn(const CommandState& state, const QString& kind) {
  const QJsonArray surfaces =
      aircraftOf(state.object(QStringLiteral("study"))).value(QStringLiteral("surfaces")).toArray();
  return !simulate::linkedFeature(simulate::surfaceNamed(surfaces, state.choice(kind + QStringLiteral("_surface"))))
              .isEmpty();
}

} // namespace

QJsonObject MainWindow::aircraftRead(const QString& study, QString* why) {
  try {
    return queryObject({{QStringLiteral("query"), QStringLiteral("simulation_surfaces")}, {QStringLiteral("study"), study}});
  } catch (const std::exception& e) {
    if (why != nullptr) {
      *why = errorText(e);
    }
    qInfo().noquote() << QStringLiteral("Aircraft of %1 not read: %2").arg(study, logname::text(modelText(e)));
    return QJsonObject();
  }
}

bool MainWindow::putAircraft(const QString& study, const QJsonObject& aircraft, const char* what) {
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                            {QStringLiteral("name"), study},
                            {QStringLiteral("aerodynamics"), aircraft}};
  if (!runModelCommand(command)) {
    qInfo().noquote() << QStringLiteral("Aircraft %1 of %2 refused: %3")
                             .arg(QLatin1String(what), study, logname::text(m_lastError));
    return false;
  }
  qInfo().noquote() << QStringLiteral("Aircraft %1 of %2: %3")
                           .arg(QLatin1String(what), study, QString::fromUtf8(compactJson(aircraft)));
  return true;
}

QStringList MainWindow::aircraftReadLines(const QJsonObject& read) const {
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  const int decimals = units.imperial ? 2 : 0;
  const auto length = [&units, decimals](const QJsonObject& of, const char* key) {
    return simulate::aircraftLength(of.value(QLatin1String(key)).toDouble(), decimals, units);
  };
  QStringList lines;
  for (const QJsonValue& value : read.value(QStringLiteral("surfaces")).toArray()) {
    const QJsonObject surface = value.toObject();
    lines << tr("%1: span %2, mean chord %3, sweep %4°, dihedral %5°")
                 .arg(str(surface, "name"), length(surface, "span"), length(surface, "mean_chord"),
                      shownNumber(surface.value(QStringLiteral("sweep")).toDouble(), 1),
                      shownNumber(surface.value(QStringLiteral("dihedral")).toDouble(), 1));
    const QString linked = str(surface.value(QStringLiteral("linked")).toObject(), "name");
    if (!linked.isEmpty()) {
      lines << tr("%1: the shape of %2").arg(str(surface, "name"), linked);
    }
    for (const QJsonValue& note : surface.value(QStringLiteral("notes")).toArray()) {
      lines << modelMessage(note.toString());
    }
  }
  const QJsonObject fuselage = read.value(QStringLiteral("fuselage")).toObject();
  if (!fuselage.isEmpty()) {
    lines << tr("Fuselage: length %1").arg(length(fuselage, "length"));
  }
  for (const QJsonValue& note : read.value(QStringLiteral("notes")).toArray()) {
    lines << modelMessage(note.toString());
  }
  return lines;
}

// ---------------------------------------------------------------------------
// Surfaces

CommandDef MainWindow::aircraftSurfacesCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.aircraft_surfaces");
  def.name = tr("Surfaces");
  def.icon = QStringLiteral("aircraft-surfaces");
  def.tooltip = tr("Tells which bodies are the wing, tail and fuselage, and shows their sections");
  def.keywords = {QStringLiteral("aerodynamics"), QStringLiteral("aircraft"), QStringLiteral("wing"),
                  QStringLiteral("tail"),         QStringLiteral("fin"),      QStringLiteral("fuselage"),
                  QStringLiteral("airfoil"),      QStringLiteral("chord"),    QStringLiteral("twist")};
  def.editedKind = QStringLiteral("aircraft surface");
  const auto typed = std::make_shared<TypedStations>();

  const auto surfaceInputs = [](const char* id, const QString& label, const QString& bodies,
                                    const QString& source) {
    const QString key = QString::fromLatin1(id);
    const auto picked = [key](const CommandState& state) {
      return !state.items(key).isEmpty() || !state.choice(linkInput(key)).isEmpty();
    };
    return std::vector<InputDef>{
        selectionInput(key, label, SelectKind::Body, 0, 0).withTooltip(bodies),
        // A wing of the design in place of the bodies' reading (mitcad#7785).
        choiceInput(linkInput(key), tr("Linked Wing"), {}, QString())
            .withChoices([key](const CommandState& state) {
              Choices choices{{QString(), QStringLiteral("None")}};
              choices += simulate::linkableWings(designFeatures(state));
              // One that is gone stays shown until another is chosen.
              const QString chosen = state.choice(linkInput(key));
              const bool there = std::any_of(choices.cbegin(), choices.cend(),
                                             [&chosen](const auto& choice) { return choice.first == chosen; });
              if (!there) {
                choices.append(qMakePair(chosen, QStringLiteral("A wing that is gone")));
              }
              return choices;
            })
            .withVisible([key](const CommandState& state) {
              return !state.choice(linkInput(key)).isEmpty() ||
                     !simulate::linkableWings(designFeatures(state)).isEmpty();
            })
            .withTooltip(tr("Takes the shape from a Wing, and the mass from its bodies or a Wing Structure's parts")),
        checkInput(linkControlsInput(key), tr("Use Its Control Surfaces"), true)
            .withVisible([key](const CommandState& state) {
              return simulate::featureType(designFeatures(state), state.choice(linkInput(key))) ==
                     QStringLiteral("wing_structure");
            })
            .withTooltip(tr("The control surfaces of the Wing Structure are the aircraft's too")),
        checkInput(key + QStringLiteral("_mirror"), tr("Half Is Modeled"))
            .withVisible(picked)
            .withTooltip(tr("The other half is its mirror image, in the mass too")),
        choiceInput(key + QStringLiteral("_source"), tr("Section Data"),
                    {{kUsual, QStringLiteral("Usual")},
                     {QStringLiteral("model"), QStringLiteral("Trained model")},
                     {QStringLiteral("estimate"), QStringLiteral("Estimate")}},
                    kUsual)
            .withVisible([picked, key](const CommandState& state) {
              // A table of the user's own is kept as it is.
              return picked(state) && !state.checked(key + QStringLiteral("_table"));
            })
            .withTooltip(source)};
  };
  const auto append = [&def](std::vector<InputDef> inputs) {
    for (InputDef& input : inputs) {
      def.inputs.append(std::move(input));
    }
  };
  append(surfaceInputs("wing", tr("Wing"), tr("The wing's bodies, without its ailerons"),
                       tr("What gives the sections' lift and drag; usual: the trained model for a wing")));
  append(surfaceInputs("tailplane", tr("Tailplane"), tr("The tailplane's bodies, without the elevator; none: tailless"),
                       tr("What gives the sections' lift and drag; usual: the estimate for a tailplane")));
  append(surfaceInputs("fin", tr("Fin"), tr("The fin's bodies, without the rudder"),
                       tr("What gives the sections' lift and drag; usual: the estimate for a fin")));
  def.inputs.append(selectionInput(QStringLiteral("fuselage"), tr("Fuselage"), SelectKind::Body, 0, 0)
                        .withTooltip(tr("Its bodies: they add drag and take from the stability")));
  // What was read, or that OK reads the bodies picked now.
  def.inputs.append(
      noteInput(QStringLiteral("read_note"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QJsonObject read = state.object(QStringLiteral("read"));
                  bool changed = false;
                  const QJsonObject before = state.object(QStringLiteral("picked"));
                  for (const char* id : {"wing", "tailplane", "fin", "fuselage"}) {
                    const QString key = QString::fromLatin1(id);
                    changed = changed || bodiesOf(state.items(key)) != before.value(key).toArray();
                  }
                  bool relinked = false;
                  for (const AircraftPart& part : kSurfaceParts) {
                    const QString key = QString::fromLatin1(part.id);
                    relinked = relinked || linkPicked(state, key) != before.value(linkInput(key)).toObject();
                  }
                  if (relinked) {
                    note.text = tr("OK reads the wings linked and the bodies picked.");
                    return note;
                  }
                  if (changed) {
                    note.text = tr("OK reads the bodies picked.");
                    return note;
                  }
                  note.text = aircraftReadLines(read).join(QLatin1Char('\n'));
                  const QString why = str(state.object(QStringLiteral("problem")), "text");
                  if (!why.isEmpty()) {
                    note.notice = why;
                    note.noticeLevel = NoticeLevel::Warning;
                  }
                  return note;
                },
                nullptr)
          .withHeading(tr("Read from the bodies"))
          .withHeadingFor([](const CommandState& state) {
            const bool linked = std::any_of(std::begin(kSurfaceParts), std::end(kSurfaceParts), [&](const auto& part) {
              return !state.choice(linkInput(QString::fromLatin1(part.id))).isEmpty();
            });
            return linked ? tr("Read from the design") : tr("Read from the bodies");
          }));
  // One section at a time: its chord and twist as read, or typed over.
  const auto hasStations = [](const CommandState& state) {
    return !state.object(QStringLiteral("read")).value(QStringLiteral("surfaces")).toArray().isEmpty();
  };
  const auto load = [typed](CommandState& state, const CommandContext&) {
    const TypedStation own = typed->value(state.choice(QStringLiteral("section_of")))
                                 .value(state.choice(QStringLiteral("section_at")));
    state.setText(QStringLiteral("chord"), own.chordText);
    state.setText(QStringLiteral("twist"), own.twistText);
  };
  def.inputs.append(
      choiceInput(QStringLiteral("section_of"), tr("Sections Of"), {}, QString())
          .withChoices([](const CommandState& state) {
            Choices choices;
            for (const QJsonValue& value :
                 state.object(QStringLiteral("read")).value(QStringLiteral("surfaces")).toArray()) {
              const QString name = str(value.toObject(), "name");
              choices.append(qMakePair(name, name));
            }
            return choices;
          })
          .withOnChange([load](CommandState& state, const CommandContext& context) {
            const QJsonObject surface =
                firstWith(state.object(QStringLiteral("read")).value(QStringLiteral("surfaces")).toArray(), "name",
                          state.choice(QStringLiteral("section_of")));
            const QJsonArray stations = surface.value(QStringLiteral("stations")).toArray();
            state.setChoice(QStringLiteral("section_at"),
                            stations.isEmpty()
                                ? QString()
                                : stationKey(stations.first().toObject().value(QStringLiteral("at")).toDouble()));
            load(state, context);
          })
          .withVisible(hasStations)
          .withTooltip(tr("The surface whose sections are shown and corrected")));
  def.inputs.append(
      choiceInput(QStringLiteral("section_at"), tr("Section"), {}, QString())
          .withChoices([typed](const CommandState& state) {
            Choices choices;
            const QString name = state.choice(QStringLiteral("section_of"));
            const QJsonObject surface = firstWith(
                state.object(QStringLiteral("read")).value(QStringLiteral("surfaces")).toArray(), "name", name);
            for (const QJsonValue& value : surface.value(QStringLiteral("stations")).toArray()) {
              const double at = value.toObject().value(QStringLiteral("at")).toDouble();
              const TypedStation own = typed->value(name).value(stationKey(at));
              const QString percent = simulate::sectionPlace(at);
              choices.append(qMakePair(stationKey(at), own.hasChord || own.hasTwist
                                                           ? tr("%1 (the study's own)").arg(percent)
                                                           : percent));
            }
            return choices;
          })
          .withOnChange(load)
          .withVisible(hasStations)
          .withTooltip(tr("From the root, 0\u00a0%, to the tip; the view shows it on the surface")));
  const auto ownNote = [](const QString& id) {
    return [id](const CommandState& state, const CommandContext&) {
      return state.text(id).trimmed().isEmpty() ? QString() : tr("The study's own value");
    };
  };
  const auto readSource = [](const CommandState& state, const CommandContext&) {
    const QJsonObject surface =
        firstWith(state.object(QStringLiteral("read")).value(QStringLiteral("surfaces")).toArray(), "name",
                  state.choice(QStringLiteral("section_of")));
    return surface.value(QStringLiteral("linked")).isObject() ? tr("Read from the linked wing")
                                                              : tr("Read from the bodies");
  };
  def.inputs.append(
      valueInput(QStringLiteral("chord"), tr("Chord"), ValueKind::Length, QString())
          .withAutoFromModel([this](const CommandState& state, const CommandContext&) {
            const QJsonObject station =
                stationOf(state.object(QStringLiteral("read")), state.choice(QStringLiteral("section_of")),
                          state.choice(QStringLiteral("section_at")));
            return station.isEmpty() ? QString()
                                     : simulate::aircraftLength(station.value(QStringLiteral("chord")).toDouble(), 1,
                                                                simulate::unitsFor(lengthUnit()));
          })
          .withAutoSource(readSource)
          .withRowNote(ownNote(QStringLiteral("chord")))
          .withVisible(hasStations)
          .withTooltip(tr("The section's length from nose to tail; empty: as read")));
  def.inputs.append(
      valueInput(QStringLiteral("twist"), tr("Twist (°)"), ValueKind::Unitless, QString())
          .withAutoFromModel([](const CommandState& state, const CommandContext&) {
            const QJsonObject station =
                stationOf(state.object(QStringLiteral("read")), state.choice(QStringLiteral("section_of")),
                          state.choice(QStringLiteral("section_at")));
            return station.isEmpty() ? QString()
                                     : shownNumber(station.value(QStringLiteral("twist")).toDouble(), 1);
          })
          .withAutoSource(readSource)
          .withRowNote(ownNote(QStringLiteral("twist")))
          .withVisible(hasStations)
          .withTooltip(tr("The section's angle to the direction of flight, nose up; empty: as read")));

  def.enabled = [this] { return isAircraftStudy(simulationStudy()); };
  const auto fill = [this, typed](const QString& study, CommandState& state, const CommandContext& context) {
    typed->clear();
    state.setObject(QStringLiteral("design"), featuresOf(context));
    const QJsonObject definition = m_snapshot.simulationStudy(study);
    const QJsonObject aircraft = aircraftOf(definition);
    state.setObject(QStringLiteral("study"), definition);
    const QJsonArray surfaces = aircraft.value(QStringLiteral("surfaces")).toArray();
    QJsonObject picked;
    for (const AircraftPart& part : kSurfaceParts) {
      const QString id = QString::fromLatin1(part.id);
      const QJsonObject surface = firstWith(surfaces, "role", id);
      const Selection picks = picksOf(surface.value(QStringLiteral("bodies")).toArray());
      state.setItems(id, picks);
      picked.insert(id, bodiesOf(picks));
      state.setChoice(linkInput(id), simulate::linkedFeature(surface));
      state.setChecked(linkControlsInput(id), simulate::linkedControls(surface));
      picked.insert(linkInput(id), linkPicked(state, id));
      state.setChecked(id + QStringLiteral("_mirror"), surface.value(QStringLiteral("mirror")).toBool());
      state.setChecked(id + QStringLiteral("_table"), !surface.value(QStringLiteral("section")).toArray().isEmpty());
      state.setChoice(id + QStringLiteral("_source"), str(surface, "section_source"));
    }
    const Selection fuselage = picksOf(aircraft.value(QStringLiteral("fuselage")).toArray());
    state.setItems(QStringLiteral("fuselage"), fuselage);
    picked.insert(QStringLiteral("fuselage"), bodiesOf(fuselage));
    state.setObject(QStringLiteral("picked"), picked);
    QString why;
    const QJsonObject read = surfaces.isEmpty() ? QJsonObject() : aircraftRead(study, &why);
    state.setObject(QStringLiteral("read"), read);
    state.setObject(QStringLiteral("problem"), {{QStringLiteral("text"), why}});
    // The typed values, each at the read station nearest to where it was
    // typed.
    const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).length;
    for (const QJsonValue& value : surfaces) {
      const QJsonObject surface = value.toObject();
      const QString name = str(surface, "name");
      const QJsonArray stations =
          firstWith(read.value(QStringLiteral("surfaces")).toArray(), "name", name).value(QStringLiteral("stations")).toArray();
      for (const QJsonValue& entry : surface.value(QStringLiteral("stations")).toArray()) {
        const QJsonObject own = entry.toObject();
        double best = 2.0;
        QString key;
        for (const QJsonValue& station : stations) {
          const double at = station.toObject().value(QStringLiteral("at")).toDouble();
          const double off = std::abs(at - own.value(QStringLiteral("at")).toDouble());
          if (off < best) {
            best = off;
            key = stationKey(at);
          }
        }
        if (key.isEmpty()) {
          continue;
        }
        TypedStation& kept = (*typed)[name][key];
        if (own.value(QStringLiteral("chord")).isDouble()) {
          kept.hasChord = true;
          kept.chord = own.value(QStringLiteral("chord")).toDouble();
          // An expression to edit in the field, with an ordinary space.
          kept.chordText = QStringLiteral("%1 %2").arg(numberText(simulate::toShown(kept.chord, unit)), unit.name);
        }
        if (own.value(QStringLiteral("twist")).isDouble()) {
          kept.hasTwist = true;
          kept.twist = own.value(QStringLiteral("twist")).toDouble();
          kept.twistText = numberText(kept.twist);
        }
      }
    }
    const QJsonObject first = read.value(QStringLiteral("surfaces")).toArray().first().toObject();
    const QJsonArray stations = first.value(QStringLiteral("stations")).toArray();
    if (!stations.isEmpty()) {
      const QString key = stationKey(stations.first().toObject().value(QStringLiteral("at")).toDouble());
      state.setChoice(QStringLiteral("section_of"), str(first, "name"));
      state.setChoice(QStringLiteral("section_at"), key);
      const TypedStation own = typed->value(str(first, "name")).value(key);
      state.setText(QStringLiteral("chord"), own.chordText);
      state.setText(QStringLiteral("twist"), own.twistText);
    }
    qInfo().noquote() << QStringLiteral("Aircraft surfaces panel: %1: %2")
                             .arg(study, read.isEmpty() ? QStringLiteral("nothing read")
                                                        : simulate::loggedText(
                                                              aircraftReadLines(read).join(QStringLiteral("; "))));
  };
  def.init = [this, fill](CommandState& state, const CommandContext& context) {
    fill(simulationStudy(), state, context);
  };
  def.load = [fill, typed](const QJsonObject& entry, CommandState& state, const CommandContext& context) {
    fill(str(entry, "study"), state, context);
    // A surface's row in the Browser: its sections.
    const QString name = str(entry, "surface");
    const QJsonObject surface =
        firstWith(state.object(QStringLiteral("read")).value(QStringLiteral("surfaces")).toArray(), "name", name);
    const QJsonArray stations = surface.value(QStringLiteral("stations")).toArray();
    if (!stations.isEmpty()) {
      const QString key = stationKey(stations.first().toObject().value(QStringLiteral("at")).toDouble());
      const TypedStation own = typed->value(name).value(key);
      state.setChoice(QStringLiteral("section_of"), name);
      state.setChoice(QStringLiteral("section_at"), key);
      state.setText(QStringLiteral("chord"), own.chordText);
      state.setText(QStringLiteral("twist"), own.twistText);
    }
  };
  def.build = [typed](const CommandState& state, const CommandContext&) -> Built {
    const QString of = state.choice(QStringLiteral("section_of"));
    const QString at = state.choice(QStringLiteral("section_at"));
    if (!of.isEmpty() && !at.isEmpty()) {
      TypedStation& own = (*typed)[of][at];
      own.chordText = state.text(QStringLiteral("chord"));
      own.twistText = state.text(QStringLiteral("twist"));
      own.hasChord = typedNumber(state, QStringLiteral("chord"));
      own.hasTwist = typedNumber(state, QStringLiteral("twist"));
      own.chord = own.hasChord ? state.value(QStringLiteral("chord")) : 0.0;
      own.twist = own.hasTwist ? state.value(QStringLiteral("twist")) : 0.0;
      if (own.hasChord && !(own.chord > 0.0)) {
        return Built::failure(MainWindow::tr("The chord must be above 0."), QStringLiteral("chord"));
      }
    }
    return Built::of(QJsonObject{{QStringLiteral("study"), str(state.object(QStringLiteral("study")), "name")},
                                 {QStringLiteral("surface"), of},
                                 {QStringLiteral("at"), at},
                                 {QStringLiteral("read"), state.object(QStringLiteral("read"))}});
  };
  // The sections read, drawn on the surfaces, the chosen one marked.
  def.acceptPreview = [this](const QJsonObject& built) {
    simulate::FlowScene scene;
    if (!built.isEmpty()) {
      scene = simulate::sectionScene(built.value(QStringLiteral("read")).toObject(), str(built, "surface"),
                                     str(built, "at").toDouble(), simulate::unitsFor(lengthUnit()));
    }
    showAircraftScene(scene);
    return QString();
  };
  def.accept = [this, typed](const CommandState& state, const CommandContext&) {
    const QJsonObject definition = state.object(QStringLiteral("study"));
    const QString study = str(definition, "name");
    QJsonObject aircraft = aircraftOf(definition);
    QJsonArray surfaces = aircraft.value(QStringLiteral("surfaces")).toArray();
    for (const AircraftPart& part : kSurfaceParts) {
      const QString id = QString::fromLatin1(part.id);
      QJsonObject surface = firstWith(surfaces, "role", id);
      const QJsonArray bodies = bodiesOf(state.items(id));
      const QString link = state.choice(linkInput(id));
      if (bodies.isEmpty() && link.isEmpty()) {
        surface = QJsonObject();
      } else {
        if (surface.isEmpty()) {
          surface = {{QStringLiteral("name"), QString::fromLatin1(part.name)}, {QStringLiteral("role"), id}};
        }
        surface.insert(QStringLiteral("bodies"), bodies);
        surface = simulate::linkedSurface(surface, link, state.checked(linkControlsInput(id)));
        surface.remove(QStringLiteral("mirror"));
        if (state.checked(id + QStringLiteral("_mirror"))) {
          surface.insert(QStringLiteral("mirror"), true);
        }
        const QString source = state.choice(id + QStringLiteral("_source"));
        surface.remove(QStringLiteral("section_source"));
        if (!source.isEmpty()) {
          surface.insert(QStringLiteral("section_source"), source);
        }
      }
      surfaces = replacedFirst(surfaces, "role", id, surface);
    }
    // The typed chords and twists of the surfaces that were read.
    for (qsizetype i = 0; i < surfaces.size(); ++i) {
      QJsonObject surface = surfaces.at(i).toObject();
      const auto own = typed->constFind(str(surface, "name"));
      if (own == typed->constEnd()) {
        continue;
      }
      std::vector<QJsonObject> rows;
      for (auto it = own->constBegin(); it != own->constEnd(); ++it) {
        QJsonObject row{{QStringLiteral("at"), it.key().toDouble()}};
        if (it->hasChord) {
          row.insert(QStringLiteral("chord"), it->chord);
        }
        if (it->hasTwist) {
          row.insert(QStringLiteral("twist"), it->twist);
        }
        if (row.size() > 1) {
          rows.push_back(row);
        }
      }
      std::sort(rows.begin(), rows.end(), [](const QJsonObject& a, const QJsonObject& b) {
        return a.value(QStringLiteral("at")).toDouble() < b.value(QStringLiteral("at")).toDouble();
      });
      QJsonArray stations;
      for (const QJsonObject& row : rows) {
        stations.append(row);
      }
      surface.remove(QStringLiteral("stations"));
      if (!stations.isEmpty()) {
        surface.insert(QStringLiteral("stations"), stations);
      }
      surfaces.replace(i, surface);
    }
    aircraft.insert(QStringLiteral("surfaces"), surfaces);
    aircraft.insert(QStringLiteral("fuselage"), bodiesOf(state.items(QStringLiteral("fuselage"))));
    if (!putAircraft(study, aircraft, "surfaces")) {
      return false;
    }
    // What was read of the bodies, or why it was not.
    if (!surfaces.isEmpty()) {
      QString why;
      const QJsonObject read = aircraftRead(study, &why);
      if (!why.isEmpty()) {
        showStatus(why, NoticeLevel::Warning);
      } else {
        showStatus(aircraftReadLines(read).join(QStringLiteral("; ")), NoticeLevel::Information);
      }
    }
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Control Surfaces

CommandDef MainWindow::aircraftControlsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.aircraft_controls");
  def.name = tr("Control Surfaces");
  def.icon = QStringLiteral("aircraft-controls");
  def.tooltip = tr("Tells where the elevator, the ailerons, the rudder and the flaps are");
  def.keywords = {QStringLiteral("aerodynamics"), QStringLiteral("aircraft"), QStringLiteral("elevator"),
                  QStringLiteral("aileron"),      QStringLiteral("rudder"),   QStringLiteral("flap"),
                  QStringLiteral("hinge")};
  def.editedKind = QStringLiteral("aircraft control surface");
  const QString labels[] = {tr("Elevator"), tr("Ailerons"), tr("Rudder"), tr("Flaps")};
  const QString tips[] = {tr("The aircraft has an elevator: it balances the flight at each speed"),
                          tr("The aircraft has ailerons: one goes up as the other goes down"),
                          tr("The aircraft has a rudder"),
                          tr("The aircraft has flaps: both go down together, and you set how far")};
  // The control surfaces of the linked Wing Structures (mitcad#7785), which
  // the aircraft has without any of the study's own.
  const auto ofWings = [](const CommandState& state) {
    return simulate::wingControls(state.object(QStringLiteral("read")),
                                  aircraftOf(state.object(QStringLiteral("study"))));
  };
  def.inputs.append(noteInput(
                        QStringLiteral("wing_note"),
                        [ofWings](const CommandState& state) {
                          QStringList lines;
                          const auto percent = [](const QJsonObject& control, const char* key) {
                            return shownNumber(100.0 * control.value(QLatin1String(key)).toDouble(), 0);
                          };
                          for (const QJsonValue& value : ofWings(state)) {
                            const QJsonObject control = value.toObject();
                            lines << tr("%1: %2 to %3\u00a0% of %4, hinge at %5\u00a0%")
                                         .arg(str(control, "name"), percent(control, "from"), percent(control, "to"),
                                              str(control, "surface"), percent(control, "hinge"));
                          }
                          InputNote note;
                          note.text = lines.join(QLatin1Char('\n'));
                          return note;
                        },
                        nullptr)
                        .withHeading(tr("From the linked wing"))
                        .withVisible([ofWings](const CommandState& state) { return !ofWings(state).isEmpty(); }));
  int index = 0;
  for (const ControlPart& part : kControlParts) {
    const QString id = QString::fromLatin1(part.kind);
    const auto on = [id](const CommandState& state) { return state.checked(id); };
    const auto read = [id](const char* key) {
      return [id, key](const CommandState& state, const CommandContext&) {
        const QJsonObject found =
            firstWith(state.object(QStringLiteral("read")).value(QStringLiteral("controls")).toArray(), "kind", id);
        return found.isEmpty() ? QString() : shownNumber(100.0 * found.value(QLatin1String(key)).toDouble(), 0);
      };
    };
    const auto share = [&](const char* key, const QString& label, const QString& tip) {
      const QString input = id + QLatin1Char('_') + QLatin1String(key);
      return valueInput(input, label, ValueKind::Unitless, QString())
          .withAutoFromModel(read(key))
          .withAutoSource([id](const CommandState& state, const CommandContext&) {
            return linkedOn(state, id) ? tr("Read from the linked wing") : tr("Read from its bodies");
          })
          .withRowNote([input](const CommandState& state, const CommandContext&) {
            return state.text(input).trimmed().isEmpty() ? QString() : tr("The study's own value");
          })
          .withVisible(on)
          .withTooltip(tip);
    };
    def.inputs.append(checkInput(id, labels[index]).withHeading(labels[index]).withTooltip(tips[index]));
    def.inputs.append(choiceInput(id + QStringLiteral("_surface"), tr("On"), {}, QString())
                          .withChoices([](const CommandState& state) {
                            Choices choices;
                            for (const QJsonValue& value : aircraftOf(state.object(QStringLiteral("study")))
                                                               .value(QStringLiteral("surfaces"))
                                                               .toArray()) {
                              const QString name = str(value.toObject(), "name");
                              choices.append(qMakePair(name, name));
                            }
                            return choices;
                          })
                          .withVisible(on)
                          .withTooltip(tr("The surface it is hinged to")));
    def.inputs.append(selectionInput(id + QStringLiteral("_bodies"), tr("Bodies"), SelectKind::Body, 0, 2)
                          .withVisible(on)
                          .withTooltip(tr("Its body, or the left and the right one; none: a part of the surface")));
    def.inputs.append(share("from", tr("From (%)"), tr("Where it begins, from the root to the tip; empty: as read")));
    def.inputs.append(share("to", tr("To (%)"), tr("Where it ends, from the root to the tip; empty: as read")));
    def.inputs.append(share("hinge", tr("Hinge (%)"),
                            tr("The hinge's place along the chord; 0: all of it turns; empty: as read")));
    ++index;
  }
  def.enabled = [this] { return isAircraftStudy(simulationStudy()); };
  const auto fill = [this](const QString& study, CommandState& state) {
    const QJsonObject definition = m_snapshot.simulationStudy(study);
    state.setObject(QStringLiteral("study"), definition);
    const QJsonObject aircraft = aircraftOf(definition);
    const QJsonArray surfaces = aircraft.value(QStringLiteral("surfaces")).toArray();
    const QJsonArray controls = aircraft.value(QStringLiteral("controls")).toArray();
    const bool reads = !controls.isEmpty() || anyLinked(aircraft);
    state.setObject(QStringLiteral("read"), reads ? aircraftRead(study) : QJsonObject());
    QStringList shown;
    for (const ControlPart& part : kControlParts) {
      const QString id = QString::fromLatin1(part.kind);
      const QJsonObject control = firstWith(controls, "kind", id);
      state.setChecked(id, !control.isEmpty());
      // On its usual surface, else on the first one there is (the wing of a
      // tailless aircraft).
      QString on = str(control, "surface");
      if (on.isEmpty()) {
        on = str(firstWith(surfaces, "role", QString::fromLatin1(part.on)), "name");
      }
      if (on.isEmpty() && !surfaces.isEmpty()) {
        on = str(surfaces.first().toObject(), "name");
      }
      state.setChoice(id + QStringLiteral("_surface"), on);
      state.setItems(id + QStringLiteral("_bodies"), picksOf(control.value(QStringLiteral("bodies")).toArray()));
      for (const char* key : {"from", "to", "hinge"}) {
        const QJsonValue value = control.value(QLatin1String(key));
        state.setText(id + QLatin1Char('_') + QLatin1String(key),
                      value.isDouble() ? numberText(100.0 * value.toDouble()) : QString());
      }
      if (!control.isEmpty()) {
        shown << QStringLiteral("%1 on %2").arg(str(control, "name"), on);
      }
    }
    qInfo().noquote() << QStringLiteral("Aircraft controls panel: %1: %2")
                             .arg(study, shown.isEmpty() ? QStringLiteral("none") : shown.join(QStringLiteral(", ")));
  };
  def.init = [this, fill](CommandState& state, const CommandContext&) { fill(simulationStudy(), state); };
  def.load = [fill](const QJsonObject& entry, CommandState& state, const CommandContext&) {
    fill(str(entry, "study"), state);
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    for (const ControlPart& part : kControlParts) {
      const QString id = QString::fromLatin1(part.kind);
      if (!state.checked(id)) {
        continue;
      }
      if (state.choice(id + QStringLiteral("_surface")).isEmpty()) {
        return Built::failure(MainWindow::tr("Tell the surfaces first: Surfaces."), id);
      }
      const QJsonObject aircraft = aircraftOf(state.object(QStringLiteral("study")));
      const QString on = state.choice(id + QStringLiteral("_surface"));
      if (linkedOn(state, id)) {
        // One of the linked wing's has its place; one the study had already
        // may take the place of such a one, and the study's reading tells
        // when it does not.
        const bool known =
            !firstWith(aircraft.value(QStringLiteral("controls")).toArray(), "kind", id).isEmpty() ||
            !simulate::wingControl(state.object(QStringLiteral("read")), aircraft, id, on).isEmpty();
        if (known) {
          continue;
        }
        for (const char* key : {"from", "to", "hinge"}) {
          const QString input = id + QLatin1Char('_') + QLatin1String(key);
          if (!typedNumber(state, input)) {
            return Built::failure(
                MainWindow::tr("The linked wing has no such control surface: type From, To and Hinge."), input);
          }
        }
        continue;
      }
      if (!state.items(id + QStringLiteral("_bodies")).isEmpty()) {
        continue;
      }
      // Without a body of its own it needs its place.
      for (const char* key : {"from", "to", "hinge"}) {
        const QString input = id + QLatin1Char('_') + QLatin1String(key);
        if (!typedNumber(state, input)) {
          return Built::failure(MainWindow::tr("Pick its bodies, or type From, To and Hinge."), input);
        }
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const QJsonObject definition = state.object(QStringLiteral("study"));
    QJsonObject aircraft = aircraftOf(definition);
    QJsonArray controls = aircraft.value(QStringLiteral("controls")).toArray();
    for (const ControlPart& part : kControlParts) {
      const QString id = QString::fromLatin1(part.kind);
      QJsonObject control = firstWith(controls, "kind", id);
      if (!state.checked(id)) {
        control = QJsonObject();
      } else {
        if (control.isEmpty()) {
          // One of the linked wing's is corrected under its own name.
          const QString own = str(simulate::wingControl(state.object(QStringLiteral("read")), aircraftOf(definition), id,
                                                        state.choice(id + QStringLiteral("_surface"))),
                                  "name");
          control = {{QStringLiteral("name"), own.isEmpty() ? QString::fromLatin1(part.name) : own},
                     {QStringLiteral("kind"), id}};
        }
        control.insert(QStringLiteral("surface"), state.choice(id + QStringLiteral("_surface")));
        control.insert(QStringLiteral("bodies"), bodiesOf(state.items(id + QStringLiteral("_bodies"))));
        for (const char* key : {"from", "to", "hinge"}) {
          const QString input = id + QLatin1Char('_') + QLatin1String(key);
          control.remove(QLatin1String(key));
          if (typedNumber(state, input)) {
            control.insert(QLatin1String(key), state.value(input) / 100.0);
          }
        }
      }
      controls = replacedFirst(controls, "kind", id, control);
    }
    aircraft.insert(QStringLiteral("controls"), controls);
    return putAircraft(str(definition, "name"), aircraft, "controls");
  };
  return def;
}

// ---------------------------------------------------------------------------
// Mass and Balance

CommandDef MainWindow::aircraftBalanceCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.aircraft_balance");
  def.name = tr("Mass and Balance");
  def.icon = QStringLiteral("aircraft-balance");
  def.tooltip = tr("Sets the aircraft's mass, its center of gravity and weights that are not modeled");
  def.keywords = {QStringLiteral("aerodynamics"), QStringLiteral("aircraft"), QStringLiteral("mass"),
                  QStringLiteral("weight"),       QStringLiteral("battery"),  QStringLiteral("center of gravity"),
                  QStringLiteral("stability")};
  const auto massUnit = [this] {
    return simulate::flowUnit(QStringLiteral("kg"), simulate::unitsFor(lengthUnit()));
  };
  const auto massLabel = [massUnit](const CommandState&) { return tr("Mass (%1)").arg(massUnit().name); };
  const auto ownNote = [](const QString& id) {
    return [id](const CommandState& state, const CommandContext&) {
      return state.text(id).trimmed().isEmpty() ? QString() : tr("The study's own value");
    };
  };
  const auto fromBodies = [](const CommandState&, const CommandContext&) {
    return tr("From the bodies' materials and the added weights");
  };
  def.inputs.append(valueInput(QStringLiteral("mass"), tr("Mass (kg)"), ValueKind::Unitless, QString())
                        .withLabel(massLabel)
                        .withKept(simulate::keptIn([massUnit](const CommandState&) { return massUnit(); }))
                        .withAutoFromModel([massUnit](const CommandState& state, const CommandContext&) {
                          const QJsonValue mass = state.object(QStringLiteral("balance")).value(QStringLiteral("mass"));
                          return mass.isDouble() ? shownNumber(simulate::toShown(mass.toDouble(), massUnit()), 3)
                                                 : QString();
                        })
                        .withAutoSource(fromBodies)
                        .withRowNote(ownNote(QStringLiteral("mass")))
                        .withHeading(tr("The whole aircraft"))
                        .withTooltip(tr("The flying aircraft's mass; empty: the bodies' by their materials, and the weights'")));
  const char* const axes[] = {"x", "y", "z"};
  const QString axisLabels[] = {tr("Center X"), tr("Center Y"), tr("Center Z")};
  for (int k = 0; k < 3; ++k) {
    const QString id = QStringLiteral("center_") + QLatin1String(axes[k]);
    def.inputs.append(
        valueInput(id, axisLabels[k], ValueKind::Length, QString())
            .withAutoFromModel([this, k](const CommandState& state, const CommandContext&) {
              const QJsonArray at =
                  state.object(QStringLiteral("balance")).value(QStringLiteral("center_of_gravity")).toArray();
              return at.size() == 3
                         ? simulate::aircraftLength(at.at(k).toDouble(), 1, simulate::unitsFor(lengthUnit()))
                         : QString();
            })
            .withAutoSource(fromBodies)
            .withRowNote(ownNote(id))
            .withTooltip(tr("The center of gravity in the design; all three empty: from the masses")));
  }
  def.inputs.append(valueInput(QStringLiteral("target"), tr("Wanted Margin (%)"), ValueKind::Unitless, QStringLiteral("10"))
                        .withTooltip(tr("The stability margin the advice aims at, by the mean chord: 5 to 15 is usual")));
  def.inputs.append(noteInput(QStringLiteral("balance_note"),
                              [](const CommandState& state) {
                                InputNote note;
                                QStringList lines;
                                for (const QJsonValue& value : state.object(QStringLiteral("balance"))
                                                                   .value(QStringLiteral("notes"))
                                                                   .toArray()) {
                                  lines << modelMessage(value.toString());
                                }
                                note.text = lines.join(QLatin1Char('\n'));
                                return note;
                              },
                              nullptr));
  def.inputs.append(
      listInput(QStringLiteral("weights"), tr("Added Weights"),
                {textInput(QStringLiteral("name"), tr("Name"))
                     .withTooltip(tr("What it is: the advice names it, so call the battery Battery")),
                 valueInput(QStringLiteral("mass"), tr("Mass (kg)"), ValueKind::Unitless, QString())
                     .withLabel(massLabel)
                     .withTooltip(tr("Its mass")),
                 valueInput(QStringLiteral("x"), tr("X"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(tr("Its place in the design along X")),
                 valueInput(QStringLiteral("y"), tr("Y"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(tr("Its place in the design along Y")),
                 valueInput(QStringLiteral("z"), tr("Z"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(tr("Its place in the design along Z"))},
                tr("Add Weight"), tr("Weight %1"), 0)
          .withTooltip(tr("What is not modeled: a battery, a motor, a receiver")));
  def.enabled = [this] { return isAircraftStudy(simulationStudy()); };
  const auto fill = [this, massUnit](const QString& study, CommandState& state) {
    const QJsonObject definition = m_snapshot.simulationStudy(study);
    const QJsonObject aircraft = aircraftOf(definition);
    const simulate::QuantityUnit unit = simulate::unitsFor(lengthUnit()).length;
    const simulate::QuantityUnit mass = massUnit();
    // Expressions to edit in the fields, with an ordinary space.
    const auto lengthText = [&unit](double mm) {
      return QStringLiteral("%1 %2").arg(numberText(simulate::toShown(mm, unit)), unit.name);
    };
    state.setObject(QStringLiteral("study"), definition);
    state.setObject(QStringLiteral("balance"),
                    aircraft.value(QStringLiteral("surfaces")).toArray().isEmpty()
                        ? QJsonObject()
                        : aircraftRead(study).value(QStringLiteral("balance")).toObject());
    const QJsonValue own = aircraft.value(QStringLiteral("mass"));
    state.setText(QStringLiteral("mass"),
                  own.isDouble() ? numberText(simulate::toShown(own.toDouble(), mass)) : QString());
    const QJsonArray center = aircraft.value(QStringLiteral("center_of_gravity")).toArray();
    const char* const names[] = {"x", "y", "z"};
    for (int k = 0; k < 3; ++k) {
      state.setText(QStringLiteral("center_") + QLatin1String(names[k]),
                    center.size() == 3 ? lengthText(center.at(k).toDouble()) : QString());
    }
    const QJsonValue target = aircraft.value(QStringLiteral("target_margin"));
    state.setText(QStringLiteral("target"), numberText(100.0 * (target.isDouble() ? target.toDouble() : 0.1)));
    const QJsonArray weights = aircraft.value(QStringLiteral("added_masses")).toArray();
    state.setRows(QStringLiteral("weights"), static_cast<int>(weights.size()));
    for (int i = 0; i < weights.size(); ++i) {
      const QJsonObject weight = weights.at(i).toObject();
      const QJsonArray at = weight.value(QStringLiteral("at")).toArray();
      const auto key = [i](const char* id) {
        return CommandState::rowKey(QStringLiteral("weights"), i, QString::fromLatin1(id));
      };
      state.setText(key("name"), str(weight, "name"));
      state.setText(key("mass"), numberText(simulate::toShown(weight.value(QStringLiteral("mass")).toDouble(), mass)));
      for (int k = 0; k < 3; ++k) {
        state.setText(key(names[k]), lengthText(at.at(k).toDouble()));
      }
    }
    qInfo().noquote() << QStringLiteral("Aircraft balance panel: %1: mass %2, %3 weights")
                             .arg(study, own.isDouble() ? QStringLiteral("own") : QStringLiteral("from the bodies"))
                             .arg(weights.size());
  };
  def.init = [this, fill](CommandState& state, const CommandContext&) { fill(simulationStudy(), state); };
  def.load = [fill](const QJsonObject& entry, CommandState& state, const CommandContext&) {
    fill(str(entry, "study"), state);
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (typedNumber(state, QStringLiteral("mass")) && !(state.value(QStringLiteral("mass")) > 0.0)) {
      return Built::failure(MainWindow::tr("The mass must be above 0."), QStringLiteral("mass"));
    }
    int typed = 0;
    for (const char* id : {"center_x", "center_y", "center_z"}) {
      typed += typedNumber(state, QLatin1String(id)) ? 1 : 0;
    }
    if (typed != 0 && typed != 3) {
      return Built::failure(MainWindow::tr("Give all three coordinates of the center of gravity, or none."),
                            typedNumber(state, QStringLiteral("center_x")) ? QStringLiteral("center_y")
                                                                           : QStringLiteral("center_x"));
    }
    for (int i = 0; i < state.rows(QStringLiteral("weights")); ++i) {
      const CommandState row = state.row(QStringLiteral("weights"), i);
      if (row.text(QStringLiteral("name")).trimmed().isEmpty()) {
        return Built::failure(MainWindow::tr("Weight %1 needs a name.").arg(i + 1),
                              CommandState::rowKey(QStringLiteral("weights"), i, QStringLiteral("name")));
      }
      if (!typedNumber(row, QStringLiteral("mass")) || !(row.value(QStringLiteral("mass")) > 0.0)) {
        return Built::failure(MainWindow::tr("Weight %1 needs a mass above 0.").arg(i + 1),
                              CommandState::rowKey(QStringLiteral("weights"), i, QStringLiteral("mass")));
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, massUnit](const CommandState& state, const CommandContext&) {
    const QJsonObject definition = state.object(QStringLiteral("study"));
    QJsonObject aircraft = aircraftOf(definition);
    const simulate::QuantityUnit mass = massUnit();
    aircraft.remove(QStringLiteral("mass"));
    if (typedNumber(state, QStringLiteral("mass"))) {
      aircraft.insert(QStringLiteral("mass"), simulate::toModel(state.value(QStringLiteral("mass")), mass));
    }
    aircraft.remove(QStringLiteral("center_of_gravity"));
    if (typedNumber(state, QStringLiteral("center_x"))) {
      aircraft.insert(QStringLiteral("center_of_gravity"),
                      QJsonArray{state.value(QStringLiteral("center_x")), state.value(QStringLiteral("center_y")),
                                 state.value(QStringLiteral("center_z"))});
    }
    aircraft.remove(QStringLiteral("target_margin"));
    if (typedNumber(state, QStringLiteral("target"))) {
      aircraft.insert(QStringLiteral("target_margin"), state.value(QStringLiteral("target")) / 100.0);
    }
    QJsonArray weights;
    for (int i = 0; i < state.rows(QStringLiteral("weights")); ++i) {
      const CommandState row = state.row(QStringLiteral("weights"), i);
      const auto place = [&row](const char* id) {
        const double value = row.value(QLatin1String(id));
        return std::isfinite(value) ? value : 0.0;
      };
      weights.append(QJsonObject{{QStringLiteral("name"), row.text(QStringLiteral("name")).trimmed()},
                                 {QStringLiteral("mass"), simulate::toModel(row.value(QStringLiteral("mass")), mass)},
                                 {QStringLiteral("at"), QJsonArray{place("x"), place("y"), place("z")}}});
    }
    aircraft.insert(QStringLiteral("added_masses"), weights);
    return putAircraft(str(definition, "name"), aircraft, "balance");
  };
  return def;
}

// ---------------------------------------------------------------------------
// Flight Conditions

CommandDef MainWindow::aircraftConditionsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.aircraft_conditions");
  def.name = tr("Flight Conditions");
  def.icon = QStringLiteral("aircraft-conditions");
  def.tooltip = tr("Sets the speed, the air and the skin the study solves with");
  def.keywords = {QStringLiteral("aerodynamics"), QStringLiteral("aircraft"),    QStringLiteral("speed"),
                  QStringLiteral("altitude"),     QStringLiteral("temperature"), QStringLiteral("rough")};
  const auto unitOf = [this](const char* unit) {
    return simulate::flowUnit(QString::fromUtf8(unit), simulate::unitsFor(lengthUnit()));
  };
  // Its text as Repeat takes it to another design (mitcad#7325).
  const auto kept = [unitOf](const char* unit) {
    return simulate::keptIn([unitOf, unit](const CommandState&) { return unitOf(unit); });
  };
  def.inputs = {
      valueInput(QStringLiteral("speed"), tr("Speed (m/s)"), ValueKind::Unitless, QString())
          .withLabel([unitOf](const CommandState&) { return tr("Speed (%1)").arg(unitOf("m/s").name); })
          .withKept(kept("m/s"))
          .withPlaceholder(tr("Best glide"))
          .withTooltip(tr("The flight of the results; empty: the one with the highest lift-to-drag ratio")),
      valueInput(QStringLiteral("height"), tr("Height (m)"), ValueKind::Unitless, QStringLiteral("0"))
          .withLabel([unitOf](const CommandState&) { return tr("Height (%1)").arg(unitOf("m").name); })
          .withKept(kept("m"))
          .withTooltip(tr("The flying place's height above the sea")),
      valueInput(QStringLiteral("temperature"), tr("Temperature (°C)"), ValueKind::Unitless, QStringLiteral("15"))
          .withLabel([unitOf](const CommandState&) { return tr("Temperature (%1)").arg(unitOf("°C").name); })
          .withKept(kept("°C"))
          .withTooltip(tr("The air's temperature there")),
      checkInput(QStringLiteral("rough"), tr("Rough Surface"))
          .withTooltip(tr("Rough from the nose on, as a 3D printed skin: more drag; the stall speed stays a smooth skin's")),
      valueInput(QStringLiteral("extra"), tr("Extra Drag Area (mm²)"), ValueKind::Unitless, QStringLiteral("0"))
          .withLabel([unitOf](const CommandState&) { return tr("Extra Drag Area (%1)").arg(unitOf("mm²").name); })
          .withKept(kept("mm²"))
          .withTooltip(tr("The drag of a landing gear or wires that are not modeled, as an area")),
      choiceInput(QStringLiteral("forward"), tr("Forward"), directionChoices(), kFound)
          .withHeading(tr("Directions"))
          .withTooltip(tr("Where the aircraft flies in the design; found: away from the tail")),
      choiceInput(QStringLiteral("up"), tr("Up"), directionChoices(), kFound)
          .withTooltip(tr("What is up in level flight; found: where the fin stands")),
  };
  def.enabled = [this] { return isAircraftStudy(simulationStudy()); };
  const auto fill = [this, unitOf](const QString& study, CommandState& state) {
    const QJsonObject definition = m_snapshot.simulationStudy(study);
    const QJsonObject aircraft = aircraftOf(definition);
    state.setObject(QStringLiteral("study"), definition);
    const auto text = [](double value, const simulate::QuantityUnit& unit) {
      return numberText(simulate::toShown(value, unit));
    };
    const QJsonValue speed = aircraft.value(QStringLiteral("speed"));
    const QJsonValue temperature = aircraft.value(QStringLiteral("temperature"));
    state.setText(QStringLiteral("speed"), speed.isDouble() ? text(speed.toDouble(), unitOf("m/s")) : QString());
    state.setText(QStringLiteral("height"), text(aircraft.value(QStringLiteral("height")).toDouble(), unitOf("m")));
    state.setText(QStringLiteral("temperature"),
                  text(temperature.isDouble() ? temperature.toDouble() : 15.0, unitOf("°C")));
    state.setText(QStringLiteral("extra"),
                  text(aircraft.value(QStringLiteral("extra_drag_area")).toDouble(), unitOf("mm²")));
    state.setChecked(QStringLiteral("rough"), aircraft.value(QStringLiteral("rough_surface")).toBool());
    state.setChoice(QStringLiteral("forward"), directionChoice(aircraft.value(QStringLiteral("forward"))));
    state.setChoice(QStringLiteral("up"), directionChoice(aircraft.value(QStringLiteral("up"))));
    qInfo().noquote() << QStringLiteral("Aircraft conditions panel: %1: speed %2")
                             .arg(study, speed.isDouble() ? numberText(speed.toDouble()) : QStringLiteral("best glide"));
  };
  def.init = [this, fill](CommandState& state, const CommandContext&) { fill(simulationStudy(), state); };
  def.load = [fill](const QJsonObject& entry, CommandState& state, const CommandContext&) {
    fill(str(entry, "study"), state);
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (typedNumber(state, QStringLiteral("speed")) && !(state.value(QStringLiteral("speed")) > 0.0)) {
      return Built::failure(MainWindow::tr("The speed must be above 0."), QStringLiteral("speed"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, unitOf](const CommandState& state, const CommandContext&) {
    const QJsonObject definition = state.object(QStringLiteral("study"));
    QJsonObject aircraft = aircraftOf(definition);
    const auto put = [&](const char* key, const char* id, const char* unit) {
      aircraft.remove(QLatin1String(key));
      if (typedNumber(state, QLatin1String(id))) {
        aircraft.insert(QLatin1String(key), simulate::toModel(state.value(QLatin1String(id)), unitOf(unit)));
      }
    };
    put("speed", "speed", "m/s");
    put("height", "height", "m");
    put("temperature", "temperature", "°C");
    put("extra_drag_area", "extra", "mm²");
    aircraft.insert(QStringLiteral("rough_surface"), state.checked(QStringLiteral("rough")));
    for (const char* key : {"forward", "up"}) {
      const QString choice = state.choice(QLatin1String(key));
      if (choice.isEmpty()) {
        aircraft.remove(QLatin1String(key));
      } else if (choice != kCustom) {
        aircraft.insert(QLatin1String(key), directionVector(choice));
      }
    }
    return putAircraft(str(definition, "name"), aircraft, "conditions");
  };
  return def;
}

// ---------------------------------------------------------------------------
// The Browser's rows

bool MainWindow::isAircraftStudy(const QString& study) const {
  return !study.isEmpty() && str(m_snapshot.simulationStudy(study), "kind") == QStringLiteral("aerodynamics");
}

bool MainWindow::runAircraftRowAction(const QString& action, const QJsonObject& study, const QString& item) {
  const QString part = item.section(QLatin1Char(':'), 0, 0);
  const QString name = item.section(QLatin1Char(':'), 1);
  const QString own = str(study, "name");
  if (action == QStringLiteral("edit")) {
    const QString command = part == QStringLiteral("control")  ? QStringLiteral("simulate.aircraft_controls")
                            : part == QStringLiteral("weight") ? QStringLiteral("simulate.aircraft_balance")
                                                               : QStringLiteral("simulate.aircraft_surfaces");
    if (const CommandDef* def = m_registry->find(command)) {
      startFeatureCommand(*def, QString(),
                          QJsonObject{{QStringLiteral("study"), own}, {QStringLiteral("surface"), name},
                                      {QStringLiteral("name"), name}});
    }
    return true;
  }
  if (action != QStringLiteral("delete")) {
    return false;
  }
  QJsonObject aircraft = aircraftOf(study);
  if (part == QStringLiteral("fuselage")) {
    aircraft.remove(QStringLiteral("fuselage"));
  } else {
    const QString list = part == QStringLiteral("control")  ? QStringLiteral("controls")
                         : part == QStringLiteral("weight") ? QStringLiteral("added_masses")
                                                            : QStringLiteral("surfaces");
    aircraft.insert(list, replacedFirst(aircraft.value(list).toArray(), "name", name, QJsonObject()));
    if (part == QStringLiteral("surface")) {
      // The control surfaces hinged to it go with it.
      QJsonArray kept;
      for (const QJsonValue& control : aircraft.value(QStringLiteral("controls")).toArray()) {
        if (str(control.toObject(), "surface") != name) {
          kept.append(control);
        }
      }
      aircraft.insert(QStringLiteral("controls"), kept);
    }
  }
  putAircraft(own, aircraft, "row deleted");
  return true;
}

} // namespace mitcad
