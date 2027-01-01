// SPDX-License-Identifier: MIT
// Loudspeaker Results (mitcad#7998, app/command-notes/simulate-loudspeaker.md,
// "The results"): one panel with Show for Box Response, Air and Walls,
// Radiation and Crossover. A page has its numbers, one chart over the
// frequencies at a time and a picture in the view at one frequency; a page
// that is not solved says what is missing. Box Response is worked out from
// the design as it is, so that a changed parameter shows at once. The curves,
// numbers and pictures are made in LoudspeakerText.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"
#include "ColorBands.hpp"
#include "KeptInUnit.hpp"
#include "LoudspeakerText.hpp"
#include "PickedProbes.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>
#include <tuple>
#include <utility>

#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kPage = QStringLiteral("page");
const QString kCurve = QStringLiteral("curve");
const QString kPicture = QStringLiteral("picture");
// The solved page whose pictures were offered last; empty before a solve.
const QString kPictured = QStringLiteral("pictured");
const QString kFrequency = QStringLiteral("frequency");
const QString kResults = QStringLiteral("results");
const QString kBox = QStringLiteral("box");
const QString kBasis = QStringLiteral("basis");
const QString kProbes = QStringLiteral("probes");
const QString kChambers = QStringLiteral("chambers");

[[maybe_unused]] const char* const kResultChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Box Response"),
    QT_TRANSLATE_NOOP("Choice", "Air and Walls"),
    QT_TRANSLATE_NOOP("Choice", "Radiation"),
    QT_TRANSLATE_NOOP("Choice", "Crossover"),
    QT_TRANSLATE_NOOP("Choice", "Air in the Box"),
    QT_TRANSLATE_NOOP("Choice", "Sound in a Section"),
    QT_TRANSLATE_NOOP("Choice", "Sound at the Walls"),
    QT_TRANSLATE_NOOP("Choice", "Walls' Movement"),
    QT_TRANSLATE_NOOP("Choice", "Sound Around the Box"),
    QT_TRANSLATE_NOOP("Choice", "Sound on the Box"),
    QT_TRANSLATE_NOOP("Choice", "To the Sides"),
    QT_TRANSLATE_NOOP("Choice", "Up and Down"),
    QT_TRANSLATE_NOOP("Choice", "Upright, Through the Driver"),
    QT_TRANSLATE_NOOP("Choice", "Automatic"),
    QT_TRANSLATE_NOOP("Choice", "Fixed")};

// How far from a probe's place its value may be taken, mm.
constexpr double kProbeReach = 30.0;

bool isPage(const CommandState& state, const char* page) { return state.choice(kPage) == QLatin1String(page); }

QJsonObject partOf(const CommandState& state, const char* part) {
  return state.object(kResults).value(QLatin1String(part)).toObject();
}

bool pageSolved(const CommandState& state) {
  return simulate::loudspeakerPageSolved(state.object(kResults), state.choice(kPage));
}

bool boxFound(const CommandState& state) {
  return simulate::loudspeakerPageSolved(state.object(kResults), QLatin1String(simulate::kBoxPage));
}

// A choice among those offered now: the panel's, else the first.
QString offered(const Choices& choices, const QString& key) {
  const bool there =
      std::any_of(choices.begin(), choices.end(), [&key](const auto& choice) { return choice.first == key; });
  return there || choices.isEmpty() ? key : choices.first().first;
}

// What the view can show of the page.
Choices pictures(const CommandState& state) {
  Choices choices;
  if (pageSolved(state) && isPage(state, simulate::kInsidePage)) {
    choices.append({QStringLiteral("air"), QStringLiteral("Sound in a Section")});
    choices.append({QStringLiteral("air_at_walls"), QStringLiteral("Sound at the Walls")});
    if (partOf(state, "inside").value(QStringLiteral("walls_moved")).toBool()) {
      choices.append({QStringLiteral("walls"), QStringLiteral("Walls' Movement")});
    }
  }
  if (pageSolved(state) && isPage(state, simulate::kOutsidePage) &&
      partOf(state, "outside").value(QStringLiteral("pictures_up_to")).toDouble() > 0.0) {
    choices.append({QStringLiteral("around"), QStringLiteral("Sound Around the Box")});
    choices.append({QStringLiteral("on_the_box"), QStringLiteral("Sound on the Box")});
  }
  choices.append({kChambers, QStringLiteral("Air in the Box")});
  return choices;
}

QString pictureOf(const CommandState& state) { return offered(pictures(state), state.choice(kPicture)); }
bool atFrequency(const CommandState& state) { return pictureOf(state) != kChambers; }
bool inSection(const CommandState& state) {
  return pictureOf(state) == QLatin1String("air") || pictureOf(state) == QLatin1String("around");
}

// The frequencies the picture can be of, Hz.
std::pair<double, double> pictureRange(const CommandState& state) {
  const bool around = isPage(state, simulate::kOutsidePage);
  const QJsonObject own = partOf(state, around ? "outside" : "inside");
  const QJsonArray frequencies = own.value(QStringLiteral("frequencies")).toArray();
  if (frequencies.isEmpty()) {
    return {0.0, 0.0};
  }
  const double last = frequencies.last().toDouble();
  return {frequencies.first().toDouble(),
          around ? std::min(last, own.value(QStringLiteral("pictures_up_to")).toDouble()) : last};
}

// The frequency a picture starts at: where the liveliest panel moves the
// most, the lowest standing wave of the air, and 1 kHz around the box.
double usualFrequency(const CommandState& state) {
  const auto [low, high] = pictureRange(state);
  double usual = 1000.0;
  if (isPage(state, simulate::kInsidePage)) {
    const QJsonObject inside = partOf(state, "inside");
    const QJsonArray waves = inside.value(QStringLiteral("standing_waves")).toArray();
    usual = pictureOf(state) == QLatin1String("walls")
                ? inside.value(QStringLiteral("liveliest")).toObject().value(kFrequency).toDouble(high)
                : waves.isEmpty() ? high : waves.first().toObject().value(kFrequency).toDouble(high);
  }
  return std::clamp(usual, low, std::max(low, high));
}

double frequencyOf(const CommandState& state) {
  const double typed = state.value(kFrequency);
  return state.text(kFrequency).trimmed().isEmpty() || !std::isfinite(typed) ? usualFrequency(state) : typed;
}

QString hertz(double frequency) {
  return simulate::withUnit(simulate::threeDigits(frequency), QStringLiteral("Hz"));
}

// The legend's unit of a picture, for a fixed range kept in another unit.
simulate::QuantityUnit legendUnit(const CommandState& state, const simulate::Units& units) {
  if (pictureOf(state) == QLatin1String("walls")) {
    return units.imperial ? simulate::QuantityUnit{QStringLiteral("mil"), 25.4} : simulate::QuantityUnit{QStringLiteral("µm")};
  }
  return simulate::QuantityUnit{QStringLiteral("dB")};
}

QString plainNumber(double value) { return QString::number(value, 'g', 6); }

// The ports the box response has now.
Choices ports(const CommandState& state) {
  Choices choices;
  for (const QJsonValue& value : partOf(state, "box").value(QStringLiteral("ports")).toArray()) {
    const QString name = str(value.toObject(), "name");
    choices.append({name, name});
  }
  return choices;
}

// The port to tune: the first one when the panel's is not there, which is also
// so when the box gets its first port, or another name for it, while the panel
// is open. Tune To starts at what that port's tuning is now.
void settlePort(CommandState& state) {
  const QString port = offered(ports(state), state.choice(QStringLiteral("port")));
  if (port == state.choice(QStringLiteral("port"))) {
    return;
  }
  state.setChoice(QStringLiteral("port"), port);
  for (const QJsonValue& value : partOf(state, "box").value(QStringLiteral("tunings")).toArray()) {
    if (str(value.toObject(), "by") == port) {
      const QString now = QString::number(value.toObject().value(kFrequency).toDouble(), 'f', 1);
      state.setText(QStringLiteral("tune_to"), now);
      state.setExpression(QStringLiteral("tune_to"), now);
      state.setValue(QStringLiteral("tune_to"), now.toDouble());
      return;
    }
  }
}

// The panel's choices brought to those offered now, after what they follow
// has changed.
void settleResults(CommandState& state) {
  const QString page = state.choice(kPage);
  state.setChoice(kCurve, offered(simulate::loudspeakerCurves(state.object(kResults), page), state.choice(kCurve)));
  const QString before = state.choice(kPicture);
  QString now = pictureOf(state);
  // Another page, or one solved meanwhile, starts at a picture of its own: the
  // air in the box, which every page offers, would stay otherwise.
  const QString pictured = pageSolved(state) ? page : QString();
  if (str(state.object(kPictured), "page") != pictured) {
    state.setObject(kPictured, {{QStringLiteral("page"), pictured}});
    now = pictures(state).first().first;
  }
  if (before != now) {
    // Another quantity: its own range and frequency.
    state.setChoice(kPicture, now);
    state.setChoice(QStringLiteral("range"), QStringLiteral("auto"));
  }
  const double typed = state.value(kFrequency);
  const auto [low, high] = pictureRange(state);
  if (std::isfinite(typed) && atFrequency(state) && (typed < low || typed > high)) {
    state.setText(kFrequency, QString());
  }
}

} // namespace

CommandDef MainWindow::loudspeakerResultsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.loudspeaker_results");
  def.name = tr("Loudspeaker Results");
  def.icon = QStringLiteral("simulate-results");
  def.tooltip = tr("Shows the response, the air and the walls, the radiation and the crossover");
  def.keywords = {QStringLiteral("simulation"),  QStringLiteral("loudspeaker"), QStringLiteral("results"),
                  QStringLiteral("response"),    QStringLiteral("impedance"),   QStringLiteral("excursion"),
                  QStringLiteral("directivity"), QStringLiteral("resonance"),   QStringLiteral("standing wave"),
                  QStringLiteral("tuning"),      QStringLiteral("frequency")};
  // What is asked besides the results, once for each state of the design.
  struct Asked {
    bool measured = false;
    QJsonArray level;
    QJsonArray impedance;
    QString basis;
    QJsonObject crossover;
  };
  const auto asked = std::make_shared<Asked>();
  const auto basisChoices = [](const CommandState& state) {
    Choices choices{{QStringLiteral("box"), QStringLiteral("Box Response")}};
    if (simulate::loudspeakerPageSolved(state.object(kResults), QLatin1String(simulate::kOutsidePage))) {
      choices.append({QStringLiteral("radiation"), QStringLiteral("Radiation")});
    }
    return choices;
  };
  const auto curvesOf = [this, asked, basisChoices](const CommandState& state) {
    simulate::LoudspeakerCurves curves;
    curves.results = state.object(kResults);
    if (isPage(state, simulate::kCrossoverPage) && boxFound(state)) {
      const QString basis = offered(basisChoices(state), state.choice(kBasis));
      if (asked->crossover.isEmpty() || asked->basis != basis) {
        asked->basis = basis;
        asked->crossover = flowQuery("loudspeaker_crossover", simulationStudy(), {{kBasis, basis}});
      }
      curves.crossover = asked->crossover;
    }
    if (state.checked(QStringLiteral("measured"))) {
      if (!asked->measured) {
        asked->measured = true;
        for (const QJsonValue& value : state.object(kBox).value(QStringLiteral("drivers")).toArray()) {
          const QJsonObject driver = value.toObject();
          if (!driver.value(QStringLiteral("measured_level")).toBool() &&
              !driver.value(QStringLiteral("measured_impedance")).toBool()) {
            continue;
          }
          try {
            const QJsonObject written = queryObject({{QStringLiteral("query"), QStringLiteral("driver_data")},
                                                     {QStringLiteral("occurrence"), str(driver, "occurrence")}})
                                            .value(QStringLiteral("written"))
                                            .toObject();
            const auto put = [&written, &driver](const char* key, QJsonArray& into) {
              const QJsonValue points = written.value(QLatin1String(key)).toObject().value(QStringLiteral("points"));
              if (points.isArray()) {
                into.append(QJsonObject{{QStringLiteral("name"), str(driver, "name")}, {QStringLiteral("points"), points}});
              }
            };
            put("response", asked->level);
            put("impedance", asked->impedance);
          } catch (const std::exception& e) {
            qInfo().noquote() << QStringLiteral("Measured curves not read: %1").arg(logname::text(modelText(e)));
          }
        }
      }
      curves.measuredLevel = asked->level;
      curves.measuredImpedance = asked->impedance;
    }
    curves.vertical = state.choice(QStringLiteral("aside")) == QLatin1String("vertical");
    const double angle = state.value(QStringLiteral("angle"));
    curves.angle = std::isfinite(angle) ? angle : 0.0;
    return curves;
  };
  const auto solved = [](const CommandState& state) { return pageSolved(state); };
  const auto drawn = [](const char* curve) {
    return [curve](const CommandState& state) {
      return pageSolved(state) && isPage(state, simulate::kOutsidePage) && state.choice(kCurve) == QLatin1String(curve);
    };
  };
  const auto tunable = [](const CommandState& state) {
    return isPage(state, simulate::kBoxPage) && boxFound(state) &&
           !partOf(state, "box").value(QStringLiteral("ports")).toArray().isEmpty();
  };
  const auto fixed = [](const CommandState& state) {
    return atFrequency(state) && state.choice(QStringLiteral("range")) == QLatin1String("fixed");
  };
  // Another of the study's panels in the place of this one.
  const auto open = [this](const char* command) { openLoudspeakerPanel(QString::fromLatin1(command), {}); };
  const auto settle = [](CommandState& state, const CommandContext&) { settleResults(state); };
  // What the unsolved page's note offers: "solve", "settings", the panel that
  // mends the box ("drivers", "crossover", "box") or nothing.
  const auto remedy = [this](const CommandState& state) -> QString {
    if (!boxFound(state)) {
      return simulate::loudspeakerRemedy(state.object(kBox));
    }
    if (m_simulationSolve && m_simulationSolveStudy == simulationStudy()) {
      return QString();
    }
    const bool inside = isPage(state, simulate::kInsidePage);
    const QJsonObject own = state.object(kBox)
                                .value(QStringLiteral("values"))
                                .toObject()
                                .value(inside ? QStringLiteral("air_and_walls") : QStringLiteral("radiation"))
                                .toObject();
    return own.value(QStringLiteral("solve")).toBool(true) ? QStringLiteral("solve") : QStringLiteral("settings");
  };
  def.inputs = {
      choiceInput(kPage, tr("Show"),
                  {{QLatin1String(simulate::kBoxPage), QStringLiteral("Box Response")},
                   {QLatin1String(simulate::kInsidePage), QStringLiteral("Air and Walls")},
                   {QLatin1String(simulate::kOutsidePage), QStringLiteral("Radiation")},
                   {QLatin1String(simulate::kCrossoverPage), QStringLiteral("Crossover")}},
                  QLatin1String(simulate::kBoxPage))
          .withOnChange(settle)
          .withTooltip(tr("The bass of the box, its air and walls, the sound around it, or the drivers' sum")),
      noteInput(QStringLiteral("missing"),
                [remedy](const CommandState& state) {
                  InputNote note;
                  if (pageSolved(state)) {
                    return note;
                  }
                  const QJsonObject box = state.object(kBox);
                  const QString problem = simulate::loudspeakerProblem(box);
                  const QString offer = remedy(state);
                  if (offer.isEmpty()) {
                    note.notice = tr("Being solved now.");
                    return note;
                  }
                  const bool found = boxFound(state);
                  note.noticeLevel = found ? NoticeLevel::Information : NoticeLevel::Warning;
                  note.notice = !found && !problem.isEmpty()
                                    ? problem
                                    : simulate::loudspeakerMissing(state.object(kResults),
                                                                   box.value(QStringLiteral("values")).toObject(),
                                                                   state.choice(kPage));
                  note.places = simulate::loudspeakerProblemPlaces(box);
                  note.actions = {offer == QLatin1String("solve")      ? tr("Solve")
                                  : offer == QLatin1String("settings")  ? tr("Loudspeaker Settings…")
                                  : offer == QLatin1String("drivers")   ? tr("Drivers…")
                                  : offer == QLatin1String("crossover") ? tr("Crossover…")
                                                                        : tr("Box…")};
                  return note;
                },
                [this, open, remedy](int, const CommandState& state, const CommandContext&) {
                  const QString offer = remedy(state);
                  if (offer == QLatin1String("solve")) {
                    runSimulationAction(QStringLiteral("solve"), simulationStudy());
                  } else if (!offer.isEmpty()) {
                    open(offer == QLatin1String("settings")    ? "simulate.loudspeaker_settings"
                         : offer == QLatin1String("drivers")   ? "simulate.loudspeaker_drivers"
                         : offer == QLatin1String("crossover") ? "simulate.loudspeaker_crossover"
                                                               : "simulate.loudspeaker_box");
                  }
                })
          .withVisible([](const CommandState& state) { return !pageSolved(state); }),
      noteInput(QStringLiteral("warnings"),
                [](const CommandState& state) {
                  InputNote note;
                  note.notice =
                      simulate::loudspeakerWarnings(state.object(kResults), state.choice(kPage)).join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) {
            return pageSolved(state) &&
                   !simulate::loudspeakerWarnings(state.object(kResults), state.choice(kPage)).isEmpty();
          }),
      choiceInput(kBasis, tr("Drawn By"), {}, QStringLiteral("box"))
          .withChoices(basisChoices)
          .withVisible([basisChoices](const CommandState& state) {
            return isPage(state, simulate::kCrossoverPage) && basisChoices(state).size() > 1;
          })
          .withTooltip(tr("The drivers' sound: by Box Response, or by the solved radiation with the box's edges")),
      choiceInput(kCurve, tr("Chart"), {}, QString())
          .withChoices([](const CommandState& state) {
            return simulate::loudspeakerCurves(state.object(kResults), state.choice(kPage));
          })
          .withVisible(solved)
          .withTooltip(tr("What is drawn over the frequencies")),
      choiceInput(QStringLiteral("aside"), tr("Angle Goes"),
                  {{QStringLiteral("horizontal"), QStringLiteral("To the Sides")},
                   {QStringLiteral("vertical"), QStringLiteral("Up and Down")}},
                  QStringLiteral("horizontal"))
          .withVisible(drawn("angle"))
          .withTooltip(tr("Beside the axis of the loudspeaker, or above and below it")),
      valueInput(QStringLiteral("angle"), tr("Angle (°)"), ValueKind::Unitless, QStringLiteral("30"))
          .withSlider(-180.0, 180.0, 0)
          .withVisible(drawn("angle"))
          .withTooltip(tr("Right or up above 0; the nearest solved angle is drawn")),
      checkInput(QStringLiteral("measured"), tr("Measured Curves"))
          .withVisible([](const CommandState& state) {
            const QString curve = state.choice(kCurve);
            if (!pageSolved(state) || isPage(state, simulate::kCrossoverPage) ||
                (curve != QLatin1String("level") && curve != QLatin1String("impedance"))) {
              return false;
            }
            const char* has = curve == QLatin1String("level") ? "measured_level" : "measured_impedance";
            const QJsonArray drivers = state.object(kBox).value(QStringLiteral("drivers")).toArray();
            return std::any_of(drivers.begin(), drivers.end(), [has](const QJsonValue& driver) {
              return driver.toObject().value(QLatin1String(has)).toBool();
            });
          })
          .withTooltip(tr("Draws the drivers' own measured curves beside the calculated ones")),
      noteInput(QStringLiteral("chart"),
                [this, curvesOf](const CommandState& state) {
                  InputNote note;
                  if (pageSolved(state)) {
                    note.chart = simulate::loudspeakerChart(curvesOf(state), state.choice(kPage), state.choice(kCurve),
                                                            simulate::unitsFor(lengthUnit()),
                                                            simulate::colorScaleOf(state.choice(QStringLiteral("colors"))));
                  }
                  return note;
                },
                nullptr)
          .withVisible(solved),
      noteInput(QStringLiteral("numbers"),
                [this, curvesOf](const CommandState& state) {
                  InputNote note;
                  if (pageSolved(state)) {
                    note.table = simulate::loudspeakerNumbers(curvesOf(state), state.choice(kPage),
                                                              simulate::unitsFor(lengthUnit()));
                    QStringList lines = simulate::loudspeakerNotes(state.object(kResults), state.choice(kPage));
                    if (const QString by = simulate::loudspeakerBasisNote(state.object(kResults));
                        isPage(state, simulate::kCrossoverPage) && !by.isEmpty()) {
                      lines.prepend(by);
                    }
                    note.text = lines.join(QLatin1Char('\n'));
                  }
                  return note;
                },
                nullptr)
          .withVisible(solved),
      choiceInput(QStringLiteral("port"), tr("Port"), {}, QString())
          .withHeading(tr("Tuning"))
          .withChoices(ports)
          .withVisible(tunable)
          .withTooltip(tr("The port whose length is changed")),
      valueInput(QStringLiteral("tune_to"), tr("Tune To (Hz)"), ValueKind::Unitless, QStringLiteral("40"))
          .withVisible(tunable)
          .withStepMinimum(0.0, true)
          .withTooltip(tr("The frequency at which the box shall resonate through the port")),
      noteInput(QStringLiteral("tune"),
                [](const CommandState& state) {
                  InputNote note;
                  const QString port = state.choice(QStringLiteral("port"));
                  for (const QJsonValue& value : state.object(kBox)
                                                     .value(QStringLiteral("values"))
                                                     .toObject()
                                                     .value(QStringLiteral("ports"))
                                                     .toArray()) {
                    const QJsonObject own = value.toObject();
                    if (str(own, "name") == port && str(own, "parameter").isEmpty()) {
                      note.text = tr("Choose the port's Length Parameter in Box: tuning changes that parameter.");
                      note.actions = {tr("Box…")};
                      return note;
                    }
                  }
                  note.text = tr("Changes the design's parameter of the port's length until the box is tuned there.");
                  note.actions = {tr("Tune")};
                  return note;
                },
                [this, open](int, const CommandState& state, const CommandContext&) {
                  const QString port = state.choice(QStringLiteral("port"));
                  for (const QJsonValue& value : state.object(kBox)
                                                     .value(QStringLiteral("values"))
                                                     .toObject()
                                                     .value(QStringLiteral("ports"))
                                                     .toArray()) {
                    if (str(value.toObject(), "name") == port && str(value.toObject(), "parameter").isEmpty()) {
                      open("simulate.loudspeaker_box");
                      return;
                    }
                  }
                  if (!std::isfinite(state.value(QStringLiteral("tune_to")))) {
                    showHint(CommandSession::tr("%1: check the value.").arg(tr("Tune To (Hz)")));
                    return;
                  }
                  QJsonObject answer;
                  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("tune_loudspeaker")},
                                        {QStringLiteral("name"), simulationStudy()},
                                        {QStringLiteral("port"), port},
                                        {kFrequency, state.value(QStringLiteral("tune_to"))}},
                                       &answer)) {
                    qInfo().noquote() << QStringLiteral("Loudspeaker not tuned: %1").arg(logname::text(m_lastError));
                    return;
                  }
                  qInfo().noquote() << QStringLiteral("Loudspeaker tuned: %1 = %2, %3 Hz")
                                           .arg(str(answer, "parameter"), str(answer, "text"))
                                           .arg(answer.value(kFrequency).toDouble(), 0, 'f', 1);
                  //: %1 a parameter's name, %2 its value, %3 a frequency.
                  showStatus(tr("%1 is %2 now: the box is tuned to %3.")
                                 .arg(str(answer, "parameter"), str(answer, "text"),
                                      hertz(answer.value(kFrequency).toDouble())),
                             NoticeLevel::Success);
                })
          .withVisible(tunable),
      choiceInput(kPicture, tr("In the View"), {}, QString())
          .withHeading(tr("Picture"))
          .withChoices(pictures)
          .withOnChange(settle)
          .withVisible([](const CommandState& state) { return pictures(state).size() > 1; })
          .withTooltip(tr("What the view shows: the sound as colors, or how the walls move")),
      valueInput(kFrequency, tr("Frequency (Hz)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState& state, const CommandContext&) { return hertz(usualFrequency(state)); })
          .withSliderSpan(
              [](const CommandState& state) {
                InputDef::SliderSpan span;
                std::tie(span.least, span.most) = pictureRange(state);
                span.resting = usualFrequency(state);
                return span;
              },
              [](double value) { return QString::number(value, 'f', 0); })
          .withVisible(atFrequency)
          .withTooltip(tr("The picture's frequency, the nearest solved one; empty: where the most happens")),
      checkInput(QStringLiteral("animate"), tr("Animate"))
          .withVisible(atFrequency)
          .withTooltip(tr("Plays the swing at the frequency, slowed down")),
      choiceInput(QStringLiteral("section_axis"), tr("Section Across"),
                  {{QString(), QStringLiteral("Upright, Through the Driver")},
                   {QStringLiteral("x"), QStringLiteral("X")},
                   {QStringLiteral("y"), QStringLiteral("Y")},
                   {QStringLiteral("z"), QStringLiteral("Z")}},
                  QString())
          .withVisible(inSection)
          .withTooltip(tr("The plane that is colored, or the axis it stands square to")),
      valueInput(QStringLiteral("section_at"), tr("Position (%)"), ValueKind::Unitless, QStringLiteral("50"))
          .withSlider(0.0, 100.0, 0)
          .withVisible([](const CommandState& state) {
            return inSection(state) && !state.choice(QStringLiteral("section_axis")).isEmpty();
          })
          .withTooltip(tr("Where the plane lies across the box along the axis")),
      choiceInput(QStringLiteral("range"), tr("Range"),
                  {{QStringLiteral("auto"), QStringLiteral("Automatic")},
                   {QStringLiteral("fixed"), QStringLiteral("Fixed")}},
                  QStringLiteral("auto"))
          .withVisible(atFrequency)
          .withTooltip(tr("The values the colors span: the picture's lowest to highest, or fixed")),
      valueInput(QStringLiteral("range_min"), tr("Lowest"), ValueKind::Unitless, QStringLiteral("0"))
          .withVisible(fixed)
          .withKept(simulate::keptIn(
              [this](const CommandState& state) { return legendUnit(state, simulate::unitsFor(lengthUnit())); }))
          .withTooltip(tr("The value of the scale's first color, in the legend's unit")),
      valueInput(QStringLiteral("range_max"), tr("Highest"), ValueKind::Unitless, QStringLiteral("100"))
          .withVisible(fixed)
          .withKept(simulate::keptIn(
              [this](const CommandState& state) { return legendUnit(state, simulate::unitsFor(lengthUnit())); }))
          .withTooltip(tr("The value of the scale's last color, in the legend's unit")),
      valueInput(QStringLiteral("bands"), tr("Bands"), ValueKind::Unitless, QStringLiteral("0"))
          .withVisible(atFrequency)
          .withStepMinimum(0.0)
          .withTooltip(tr("Flat color bands; 0 for smooth colors")),
      simulationColorScaleInput(),
      selectionInput(QStringLiteral("probe"), tr("Probes"), SelectKind::Face, 0, 1)
          .withVisible(atFrequency)
          .withTooltip(tr("Click the box where the picture's value is to be read: each click adds a probe"))
          .withOnPick([this](const SelectionItem& item, CommandState& state, const CommandContext&) {
            const QJsonArray at = simulationProbeAt(item);
            if (at.isEmpty()) {
              return;
            }
            QJsonObject probes = state.object(kProbes);
            const QString name = simulate::nextProbeName(probes);
            QJsonArray picked = probes.value(QStringLiteral("picked")).toArray();
            picked.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("at"), at}});
            probes.insert(QStringLiteral("picked"), picked);
            state.setObject(kProbes, probes);
            qInfo().noquote() << QStringLiteral("Simulation probe picked: %1 at %2")
                                     .arg(name, QString::fromUtf8(QJsonDocument(at).toJson(QJsonDocument::Compact)));
          })
          .withItemsText([](const Selection&, const CommandState& state, const CommandContext&) {
            return MainWindow::tr("%n probe(s)", nullptr, static_cast<int>(simulate::shownProbes(state).size()));
          }),
      checkInput(QStringLiteral("clear_probes"), tr("Clear Probes"))
          .withTooltip(tr("Takes the probes the study keeps off it"))
          .withVisible([](const CommandState& state) {
            return !state.object(kProbes).value(QStringLiteral("kept")).toArray().isEmpty();
          }),
      noteInput(QStringLiteral("keep"),
                [](const CommandState&) {
                  InputNote note;
                  note.actions = {tr("Keep Result")};
                  return note;
                },
                [this](int, const CommandState&, const CommandContext&) { keepFlowResult(simulationStudy(), QString()); })
          .withVisible(boxFound)
          .withTooltip(tr("Keeps the numbers, the curves and the parameters' values under a name")),
      noteInput(QStringLiteral("limits"),
                [](const CommandState& state) {
                  InputNote note;
                  QStringList lines;
                  for (const QJsonValue& value : state.object(kBox).value(QStringLiteral("limits")).toArray()) {
                    lines << modelMessage(value.toString());
                  }
                  note.text = lines.join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withHeading(tr("What the results do not know")),
  };
  for (const InputDef& input : flowParameterInputs()) {
    def.inputs.push_back(input);
  }
  const auto fill = [this, asked](CommandState& state, bool opening) {
    *asked = Asked();
    m_loudspeakerRevision = documentRevision();
    const QString study = simulationStudy();
    const QJsonObject results =
        flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
    state.setObject(kResults, results);
    state.setObject(kBox, flowQuery("loudspeaker_box", study));
    if (opening) {
      state.setObject(kProbes, {{QStringLiteral("kept"), m_snapshot.simulationStudy(study).value(kProbes).toArray()},
                                {QStringLiteral("picked"), QJsonArray()}});
      // What the study showed last.
      const QJsonObject last = m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject();
      if (!str(last, "page").isEmpty()) {
        state.setChoice(kPage, str(last, "page"));
        state.setChoice(kCurve, str(last, "curve"));
        state.setChoice(kPicture, str(last, "picture"));
        state.setObject(kPictured, {{QStringLiteral("page"), str(last, "pictured")}});
      }
      if (last.value(kFrequency).isDouble()) {
        state.setText(kFrequency, plainNumber(last.value(kFrequency).toDouble()));
        state.setValue(kFrequency, last.value(kFrequency).toDouble());
      }
      state.setChoice(QStringLiteral("colors"), simulate::colorScaleKey(simulate::colorScaleOf(str(last, "colors"))));
    }
    settlePort(state);
    settleResults(state);
    fillFlowParameters(state, study);
    qInfo().noquote() << simulate::loudspeakerLog(study, results);
  };
  def.init = [fill](CommandState& state, const CommandContext&) { fill(state, true); };
  def.modelChanged = [fill](CommandState& state, const CommandContext&) {
    QElapsedTimer timer;
    timer.start();
    fill(state, false);
    qInfo().noquote() << QStringLiteral("Loudspeaker results follow the design: %1 ms").arg(timer.elapsed());
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    followFlowParameters(state);
    QJsonObject display{{QStringLiteral("page"), state.choice(kPage)},
                        {QStringLiteral("curve"), state.choice(kCurve)},
                        {QStringLiteral("picture"), pictureOf(state)},
                        {kPictured, str(state.object(kPictured), "page")},
                        {QStringLiteral("colors"), state.choice(QStringLiteral("colors"))},
                        {kProbes, simulate::shownProbes(state)}};
    if (atFrequency(state)) {
      const auto [low, high] = pictureRange(state);
      const double frequency = frequencyOf(state);
      if (!(frequency >= low * (1.0 - 1e-9) && frequency <= high * (1.0 + 1e-9))) {
        return Built::failure(
            tr("Choose a frequency from %1 to %2: the pictures reach that far.").arg(hertz(low), hertz(high)), kFrequency);
      }
      display.insert(kFrequency, frequency);
      if (state.checked(QStringLiteral("animate"))) {
        display.insert(QStringLiteral("animate"), true);
      }
      const QString axis = state.choice(QStringLiteral("section_axis"));
      if (inSection(state) && !axis.isEmpty()) {
        const double share = std::clamp(state.value(QStringLiteral("section_at")), 0.0, 100.0) / 100.0;
        display.insert(QStringLiteral("section"),
                       QJsonObject{{QStringLiteral("normal"),
                                    QJsonArray{axis == QLatin1String("x") ? 1.0 : 0.0,
                                               axis == QLatin1String("y") ? 1.0 : 0.0,
                                               axis == QLatin1String("z") ? 1.0 : 0.0}},
                                   {QStringLiteral("share"), std::isfinite(share) ? share : 0.5}});
      }
      const double least = state.value(QStringLiteral("range_min"));
      const double most = state.value(QStringLiteral("range_max"));
      const bool fixedRange = state.choice(QStringLiteral("range")) == QLatin1String("fixed");
      if (fixedRange && !(most > least)) {
        return Built::failure(tr("The highest value must be above the lowest."), QStringLiteral("range_max"));
      }
      if (const QString why = simulate::bandsProblem(state); !why.isEmpty()) {
        return Built::failure(why, QStringLiteral("bands"));
      }
      display.insert(QStringLiteral("view"),
                     QJsonObject{{QStringLiteral("fixed"), fixedRange},
                                 {QStringLiteral("min"), fixedRange ? least : 0.0},
                                 {QStringLiteral("max"), fixedRange ? most : 0.0},
                                 {QStringLiteral("bands"), simulate::bandsOf(state)}});
    }
    return Built::of(QJsonObject{{QStringLiteral("study"), simulationStudy()}, {QStringLiteral("flow"), display}});
  };
  def.acceptPreview = [this](const QJsonObject& field) {
    if (field.isEmpty()) {
      if (!m_simulationKept) {
        clearSimulationShown();
      }
      return QString();
    }
    m_simulationKept = false;
    const QString study = str(field, "study");
    const QJsonObject display = field.value(QStringLiteral("flow")).toObject();
    // What the study's eye and its tab show again: at rest, with the probes
    // the study keeps then.
    QJsonObject kept = display;
    kept.remove(QStringLiteral("animate"));
    kept.remove(kProbes);
    m_simulationDisplays.insert(study, {{QStringLiteral("study"), study}, {QStringLiteral("flow"), kept}});
    return showLoudspeaker(study, display);
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    if (m_simulationShown.empty() || !keepSimulationProbes(state)) {
      return false;
    }
    m_simulationKept = true;
    if (!m_simulationResultsOn) {
      m_simulationResultsOn = true;
      qInfo().noquote() << QStringLiteral("Simulation results switch: on by Results");
    }
    qInfo().noquote() << QStringLiteral("Simulation results kept in the view: %1").arg(m_simulationShown.study);
    return true;
  };
  return def;
}

void MainWindow::followLoudspeakerResults() {
  if (m_loudspeakerRevision < 0 || !m_session || m_session->done() ||
      m_session->def().id != QLatin1String("simulate.loudspeaker_results") || modelBusy() ||
      documentRevision() == m_loudspeakerRevision) {
    return;
  }
  m_loudspeakerRevision = -1; // once for this change
  TestSync::singleShot(0, this, [this] {
    // The panel's own Design Parameters have read it again already.
    if (m_loudspeakerRevision < 0) {
      refreshFlowPanel();
    }
  });
}

QString MainWindow::showLoudspeaker(const QString& study, const QJsonObject& display) {
  const QString picture = str(display, "picture").isEmpty() ? kChambers : str(display, "picture");
  const QJsonObject box = flowQuery("loudspeaker_box", study);
  if (picture == kChambers || !box.value(QStringLiteral("found")).toBool()) {
    stopSimulationAnimation();
    // The air found, or where the box leaks.
    const simulate::ResultsMesh mesh = loudspeakerBoxMesh(study, box, QJsonObject());
    if (mesh.empty()) {
      return simulate::loudspeakerProblem(box);
    }
    m_simulationCurrent = true;
    setSimulationShown(mesh);
    return QString();
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("loudspeaker_picture")},
                      {QStringLiteral("study"), study},
                      {QStringLiteral("show"), picture},
                      {kFrequency, display.value(kFrequency)}};
  if (display.contains(QStringLiteral("section"))) {
    request.insert(QStringLiteral("section"), display.value(QStringLiteral("section")));
  }
  QJsonObject answer;
  try {
    answer = queryObject(request);
  } catch (const std::exception& e) {
    // Out of date since the picture was chosen.
    stopSimulationAnimation();
    qInfo().noquote() << QStringLiteral("Loudspeaker picture of %1 refused: %2").arg(study, logname::text(modelText(e)));
    return errorText(e);
  }
  const bool played = display.value(QStringLiteral("animate")).toBool();
  simulate::LoudspeakerPicture shown =
      simulate::loudspeakerPicture(answer, box, played, simulate::unitsFor(lengthUnit()),
                                   simulate::colorScaleOf(str(display, "colors")),
                                   display.value(QStringLiteral("view")).toObject());
  shown.mesh.study = study;
  if (shown.motion.empty()) {
    const QJsonArray probes = display.contains(kProbes) ? display.value(kProbes).toArray()
                                                        : m_snapshot.simulationStudy(study).value(kProbes).toArray();
    for (const QJsonValue& value : probes) {
      const QJsonObject probe = value.toObject();
      shown.mesh.probes.push_back(simulate::loudspeakerProbe(shown.mesh, str(probe, "name"),
                                                             probe.value(QStringLiteral("at")).toArray(), kProbeReach));
    }
  }
  m_simulationCurrent = true;
  qInfo().noquote() << QStringLiteral("Loudspeaker picture of %1: %2 at %3 Hz")
                           .arg(study, picture)
                           .arg(answer.value(kFrequency).toDouble(), 0, 'f', 0);
  // Goes on from where it is when another picture is played.
  const double phase = m_simulationAnimation.empty() ? 0.0 : m_simulationAnimationPhase;
  setSimulationShown(shown.mesh, shown.motion.empty());
  if (shown.motion.empty()) {
    stopSimulationAnimation();
  } else {
    startSimulationAnimation(shown.motion, phase);
  }
  return QString();
}

} // namespace mitcad
