// SPDX-License-Identifier: MIT
// The target Lightest in words (mitcad#6645): see LightestResults.hpp.
#include "LightestResults.hpp"

#include <algorithm>
#include <cmath>

#include <QChar>
#include <QCoreApplication>
#include <QJsonValue>

namespace mitcad::simulate {
namespace {

// A value to four figures, in the user's locale: "0.1234", "12.34", "1234".
QString figures(double value) {
  if (value == 0.0 || !std::isfinite(value)) {
    return localNumber(0.0, 0);
  }
  const int magnitude = static_cast<int>(std::floor(std::log10(std::abs(value))));
  return localNumber(value, std::clamp(3 - magnitude, 0, 6));
}

// A safety factor or a multiplier to a hundredth. One under what is wanted is
// not rounded up to it.
QString factorText(double value, double wanted) {
  const double shown = value < wanted ? std::floor(value * 100.0) / 100.0 : value;
  return localNumber(shown, 2);
}

QString wantedText(double wanted) { return QString::number(wanted, 'g', 4); }

QString massText(double mass, bool print, const Units& units) {
  // A shape's in kg, a print's in g as everywhere in its results.
  return print ? withUnit(localNumber(mass, 1), QStringLiteral("g"))
               : withUnit(figures(toShown(mass, units.mass)), units.mass.name);
}

QString percentText(double share) {
  return withUnit(localNumber(100.0 * share, 1), QStringLiteral("%"));
}

// Whether it is a print's: it has a factor of its material apart.
bool isPrint(const QJsonObject& lightest) { return lightest.value(QStringLiteral("material_safety")).isDouble(); }

double wantedFactor(const QJsonObject& lightest) {
  return lightest.value(QStringLiteral("wanted")).toObject().value(QStringLiteral("safety_factor")).toDouble();
}

// A message of the model as a sentence of its own.
QString sentence(QString text) {
  text = text.trimmed();
  if (text.isEmpty()) {
    return text;
  }
  text.replace(0, 1, text.at(0).toUpper());
  return text.endsWith(QLatin1Char('.')) ? text : text + QLatin1Char('.');
}

QStringList sentencesOf(const QJsonObject& lightest, const Say& say, const std::function<bool(const QJsonObject&)>& of) {
  QStringList out;
  for (const QJsonValue& value : lightest.value(QStringLiteral("messages")).toArray()) {
    const QJsonObject message = value.toObject();
    if (of(message)) {
      const QString text = message.value(QStringLiteral("text")).toString();
      out << sentence(say ? say(text) : text);
    }
  }
  return out;
}

bool saysBuckling(const QJsonObject& message) {
  return message.value(QStringLiteral("id")).toString() == QStringLiteral("buckling");
}

// The lower of a print's two factors, NaN without one.
double lowerFactor(const QJsonObject& of) {
  double lowest = std::nan("");
  for (const char* key : {"min_material_safety", "min_layer_safety"}) {
    const QJsonValue value = of.value(QLatin1String(key));
    if (value.isDouble() && !(lowest <= value.toDouble())) {
      lowest = value.toDouble();
    }
  }
  return lowest;
}

} // namespace

QStringList lightestLines(const QJsonObject& lightest, double share, const Units& units) {
  QStringList lines;
  const bool print = isPrint(lightest);
  const double wanted = wantedFactor(lightest);
  const QJsonValue mass = lightest.value(QStringLiteral("mass"));
  if (mass.isDouble()) {
    lines << (print
                  //: %1 the mass with its unit ("12.3 g"), %2 a percentage with its sign ("21.4 %").
                  ? QCoreApplication::translate("SimulationLightest", "Mass %1, mean infill %2")
                  //: %1 the mass with its unit ("0.12 kg"), %2 a percentage with its sign ("21.4 %").
                  : QCoreApplication::translate("SimulationLightest", "Mass %1, %2 of the design space"))
                 .arg(massText(mass.toDouble(), print, units), percentText(share));
  } else {
    // Bodies of several densities, or none known.
    //: %1 a percentage with its sign ("21.4 %").
    lines << QCoreApplication::translate("SimulationLightest", "%1 of the design space").arg(percentText(share));
  }
  if (print) {
    lines << QCoreApplication::translate("SimulationLightest", "Material safety factor %1, at least %2 wanted")
                 .arg(factorText(lightest.value(QStringLiteral("material_safety")).toDouble(), wanted),
                      wantedText(wanted));
    const QJsonValue layer = lightest.value(QStringLiteral("layer_safety"));
    if (layer.isDouble()) {
      lines << QCoreApplication::translate("SimulationLightest", "Layer adhesion safety factor %1, at least %2 wanted")
                   .arg(factorText(layer.toDouble(), wanted), wantedText(wanted));
    }
  } else if (lightest.value(QStringLiteral("safety_factor")).isDouble()) {
    lines << QCoreApplication::translate("SimulationLightest", "Lowest safety factor %1, at least %2 wanted")
                 .arg(factorText(lightest.value(QStringLiteral("safety_factor")).toDouble(), wanted),
                      wantedText(wanted));
  }
  const QJsonValue kept = lightest.value(QStringLiteral("kept_safety_factor"));
  if (kept.isDouble()) {
    lines << QCoreApplication::translate("SimulationLightest", "Lowest safety factor in the kept regions %1")
                 .arg(factorText(kept.toDouble(), wanted));
  }
  const QJsonValue moved = lightest.value(QStringLiteral("displacement"));
  if (moved.isDouble()) {
    const auto length = [&units](double value) {
      return withUnit(figures(toShown(value, units.length)), units.length.name);
    };
    const QJsonValue limit =
        lightest.value(QStringLiteral("wanted")).toObject().value(QStringLiteral("max_displacement"));
    if (limit.isDouble()) {
      //: Both with their unit ("0.12 mm").
      lines << QCoreApplication::translate("SimulationLightest",
                                           "Largest displacement of the loaded faces %1, at most %2 allowed")
                   .arg(length(moved.toDouble()), length(limit.toDouble()));
    } else {
      //: %1 with its unit ("0.12 mm").
      lines << QCoreApplication::translate("SimulationLightest",
                                           "Largest displacement of the loaded faces %1, not limited")
                   .arg(length(moved.toDouble()));
    }
  }
  for (const QJsonValue& value : lightest.value(QStringLiteral("buckling")).toArray()) {
    const QJsonObject entry = value.toObject();
    const QString name = entry.value(QStringLiteral("load_case")).toString();
    const QJsonValue multiplier = entry.value(QStringLiteral("multiplier"));
    const QJsonValue none = entry.value(QStringLiteral("no_multiplier_up_to"));
    if (multiplier.isDouble()) {
      //: %1 the load case, %2 how many times its loads buckle the shape, %3 the wanted safety factor.
      lines << QCoreApplication::translate("SimulationLightest", "Buckling multiplier in %1: %2, at least %3 wanted")
                   .arg(name, factorText(multiplier.toDouble(), wanted), wantedText(wanted));
    } else if (none.isDouble()) {
      //: %1 the load case, %2 a multiplier of its loads.
      lines << QCoreApplication::translate("SimulationLightest", "Buckling multiplier in %1: over %2")
                   .arg(name, figures(none.toDouble()));
    }
  }
  return lines;
}

QString lightestRoundLine(const QJsonObject& lightest, const QJsonObject& round, const Units& units) {
  const QString number = QString::number(round.value(QStringLiteral("round")).toInt());
  const bool chosen = round.value(QStringLiteral("chosen")).toBool();
  if (round.value(QStringLiteral("error")).isString()) {
    if (chosen) {
      //: %1 the round's number; chosen: this round's shape is the result.
      return QCoreApplication::translate("SimulationLightest", "Round %1 (chosen): the shape could not be checked")
          .arg(number);
    }
    //: %1 the round's number.
    return QCoreApplication::translate("SimulationLightest", "Round %1: the shape could not be checked").arg(number);
  }
  const QJsonValue mass = round.value(QStringLiteral("mass"));
  const QString amount = mass.isDouble() ? massText(mass.toDouble(), isPrint(lightest), units)
                                         : percentText(round.value(QStringLiteral("share")).toDouble());
  const QString factor =
      factorText(round.value(QStringLiteral("safety_factor")).toDouble(), wantedFactor(lightest));
  if (round.value(QStringLiteral("holds")).toBool()) {
    if (chosen) {
      //: %1 the round's number, %2 the mass with its unit ("0.12 kg") or the share of the design space ("21.4 %"), %3 the lowest safety factor; chosen: this round's shape is the result.
      return QCoreApplication::translate("SimulationLightest",
                                         "Round %1 (chosen): %2, lowest safety factor %3, holds")
          .arg(number, amount, factor);
    }
    //: %1 the round's number, %2 the mass with its unit ("0.12 kg") or the share of the design space ("21.4 %"), %3 the lowest safety factor.
    return QCoreApplication::translate("SimulationLightest", "Round %1: %2, lowest safety factor %3, holds")
        .arg(number, amount, factor);
  }
  if (chosen) {
    //: %1 the round's number, %2 the mass with its unit ("0.12 kg") or the share of the design space ("21.4 %"), %3 the lowest safety factor; chosen: this round's shape is the result.
    return QCoreApplication::translate("SimulationLightest",
                                       "Round %1 (chosen): %2, lowest safety factor %3, does not hold")
        .arg(number, amount, factor);
  }
  //: %1 the round's number, %2 the mass with its unit ("0.12 kg") or the share of the design space ("21.4 %"), %3 the lowest safety factor.
  return QCoreApplication::translate("SimulationLightest", "Round %1: %2, lowest safety factor %3, does not hold")
      .arg(number, amount, factor);
}

QStringList lightestRoundLines(const QJsonObject& lightest, const Units& units) {
  QStringList lines;
  for (const QJsonValue& value : lightest.value(QStringLiteral("rounds")).toArray()) {
    lines << lightestRoundLine(lightest, value.toObject(), units);
  }
  return lines;
}

QStringList lightestSentences(const QJsonObject& lightest, bool buckling, const Say& say) {
  return sentencesOf(lightest, say,
                     [buckling](const QJsonObject& message) { return buckling || !saysBuckling(message); });
}

QStringList bucklingSentences(const QJsonObject& lightest, const Say& say) {
  return sentencesOf(lightest, say, saysBuckling);
}

QJsonArray bucklingPlaces(const QJsonObject& lightest) {
  QJsonArray places;
  for (const QJsonValue& value : lightest.value(QStringLiteral("messages")).toArray()) {
    const QJsonObject message = value.toObject();
    const QJsonArray at = message.value(QStringLiteral("at")).toArray();
    if (saysBuckling(message) && at.size() == 3) {
      places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")}, {QStringLiteral("at"), at}});
    }
  }
  return places;
}

bool lightestWarns(const QJsonObject& lightest) {
  const QJsonArray messages = lightest.value(QStringLiteral("messages")).toArray();
  return std::any_of(messages.begin(), messages.end(), [](const QJsonValue& message) {
    return message.toObject().value(QStringLiteral("level")).toString() == QStringLiteral("warning");
  });
}

bool lightestSucceeded(const QJsonObject& lightest) {
  const QJsonArray messages = lightest.value(QStringLiteral("messages")).toArray();
  return !lightestWarns(lightest) && !messages.isEmpty() &&
         messages.first().toObject().value(QStringLiteral("level")).toString() == QStringLiteral("success");
}

QString lightestSummary(const QString& study, const QJsonObject& lightest, double share, const Units& units,
                        const Say& say) {
  // The end, then the numbers, then a thin member that can buckle; what else
  // there is to say stands in Results.
  const QStringList ends = lightestSentences(lightest, false, say);
  const QString end = ends.isEmpty() ? QString() : ends.first();
  //: %1 the study, %2 how the search ended, as a sentence, %3 its numbers, separated by semicolons.
  QString said = QCoreApplication::translate("SimulationLightest", "%1: %2 %3.")
                     .arg(study, end, lightestLines(lightest, share, units).join(QStringLiteral("; ")));
  const QStringList thin = bucklingSentences(lightest, say);
  if (!thin.isEmpty()) {
    said += QLatin1Char(' ') + thin.join(QLatin1Char(' '));
  }
  return said;
}

QStringList lessPlasticLines(const QJsonObject& optimised) {
  QStringList lines;
  const QJsonObject lightest = optimised.value(QStringLiteral("lightest")).toObject();
  const double wanted = wantedFactor(lightest);
  const QJsonValue own = lightest.value(QStringLiteral("less_than_own"));
  if (own.isDouble()) {
    const double less = own.toDouble();
    const double factor = lowerFactor(lightest.value(QStringLiteral("own")).toObject());
    lines << (less >= 0.0
                  //: %1 a percentage with its sign, %2 the lowest safety factor of the study's own print.
                  ? QCoreApplication::translate(
                        "SimulationLightest",
                        "%1 less plastic than the study's own print settings, whose lowest safety factor is %2")
                  //: %1 a percentage with its sign, %2 the lowest safety factor of the study's own print.
                  : QCoreApplication::translate(
                        "SimulationLightest",
                        "%1 more plastic than the study's own print settings, whose lowest safety factor is %2"))
                 .arg(percentText(std::abs(less)),
                      // An unknown one is a dash, no word put into the sentence (mitcad#7143).
                      std::isfinite(factor) ? factorText(factor, wanted) : QString(QChar(0x2013)));
  }
  const QJsonValue even = lightest.value(QStringLiteral("less_than_uniform"));
  if (even.isDouble()) {
    const QJsonObject uniform = optimised.value(QStringLiteral("uniform")).toObject();
    //: %1 how much less plastic and %2 the uniform infill's density, both with their percent sign.
    lines << QCoreApplication::translate("SimulationLightest",
                                         "%1 less plastic than the lightest uniform infill that holds, %2")
                 .arg(percentText(std::max(0.0, even.toDouble())),
                      percentText(uniform.value(QStringLiteral("density")).toDouble() / 100.0));
  }
  return lines;
}

QString lightestSolvingText(const QString& study, const QJsonObject& progress, int iteration, const Units& units) {
  if (progress.value(QStringLiteral("round")).toInt() == 0) {
    //: %1 the study.
    return QCoreApplication::translate("SimulationLightest", "Solving %1: analyzing the whole design space").arg(study);
  }
  const QString round = QString::number(progress.value(QStringLiteral("round")).toInt());
  const QString rounds = QString::number(progress.value(QStringLiteral("rounds")).toInt());
  const QString step = progress.value(QStringLiteral("step")).toString();
  const bool checking = step == QStringLiteral("check");
  const bool buckling = step == QStringLiteral("buckling");
  const QString at = QString::number(iteration);
  const QJsonValue mass = progress.value(QStringLiteral("mass"));
  const QJsonValue factor = progress.value(QStringLiteral("safety_factor"));
  // The start of the first round: nothing is known of the shape yet.
  if (!factor.isDouble()) {
    if (checking) {
      //: %1 the study, %2 of %3 the rounds.
      return QCoreApplication::translate("SimulationLightest",
                                         "Solving %1: round %2 of %3, checking the shape as a body")
          .arg(study, round, rounds);
    }
    if (buckling) {
      //: %1 the study, %2 of %3 the rounds.
      return QCoreApplication::translate("SimulationLightest", "Solving %1: round %2 of %3, checking for buckling")
          .arg(study, round, rounds);
    }
    //: %1 the study, %2 of %3 the rounds, %4 the design iteration.
    return QCoreApplication::translate("SimulationLightest", "Solving %1: round %2 of %3, iteration %4")
        .arg(study, round, rounds, at);
  }
  const QString safety = localNumber(factor.toDouble(), 2);
  // Bodies of different or unknown densities have no mass here.
  if (!mass.isDouble()) {
    if (checking) {
      //: %1 the study, %2 of %3 the rounds.
      return QCoreApplication::translate(
                 "SimulationLightest",
                 "Solving %1: round %2 of %3, checking the shape as a body, safety factor %4")
          .arg(study, round, rounds, safety);
    }
    if (buckling) {
      //: %1 the study, %2 of %3 the rounds.
      return QCoreApplication::translate("SimulationLightest",
                                         "Solving %1: round %2 of %3, checking for buckling, safety factor %4")
          .arg(study, round, rounds, safety);
    }
    //: %1 the study, %2 of %3 the rounds, %4 the design iteration.
    return QCoreApplication::translate("SimulationLightest",
                                       "Solving %1: round %2 of %3, iteration %4, safety factor %5")
        .arg(study, round, rounds, at, safety);
  }
  const QString weight = massText(mass.toDouble(), false, units);
  if (checking) {
    //: %1 the study, %2 of %3 the rounds, %4 the mass with its unit ("0.12 kg").
    return QCoreApplication::translate(
               "SimulationLightest",
               "Solving %1: round %2 of %3, checking the shape as a body, %4 so far, safety factor %5")
        .arg(study, round, rounds, weight, safety);
  }
  if (buckling) {
    //: %1 the study, %2 of %3 the rounds, %4 the mass with its unit ("0.12 kg").
    return QCoreApplication::translate(
               "SimulationLightest", "Solving %1: round %2 of %3, checking for buckling, %4 so far, safety factor %5")
        .arg(study, round, rounds, weight, safety);
  }
  //: %1 the study, %2 of %3 the rounds, %4 the design iteration, %5 the mass with its unit ("0.12 kg").
  return QCoreApplication::translate("SimulationLightest",
                                     "Solving %1: round %2 of %3, iteration %4, %5 so far, safety factor %6")
      .arg(study, round, rounds, at, weight, safety);
}

QString lightestLog(const QString& study, const QJsonObject& lightest) {
  if (lightest.isEmpty()) {
    return QString();
  }
  const auto number = [](const QJsonValue& value) {
    return value.isDouble() ? QString::number(value.toDouble(), 'g', 4) : QStringLiteral("none");
  };
  const QJsonObject wanted = lightest.value(QStringLiteral("wanted")).toObject();
  double buckling = std::nan("");
  for (const QJsonValue& value : lightest.value(QStringLiteral("buckling")).toArray()) {
    const QJsonValue multiplier = value.toObject().value(QStringLiteral("multiplier"));
    if (multiplier.isDouble() && !(buckling <= multiplier.toDouble())) {
      buckling = multiplier.toDouble();
    }
  }
  return QStringLiteral("Simulation lightest of %1: holds %2, end %3, mass %4, safety %5 of %6, displacement %7 of %8, "
                        "buckling %9, rounds %10")
      .arg(study,
           lightest.value(QStringLiteral("holds")).toBool() ? QStringLiteral("yes") : QStringLiteral("no"),
           lightest.value(QStringLiteral("end")).toString(), number(lightest.value(QStringLiteral("mass"))),
           number(lightest.value(QStringLiteral("safety_factor"))),
           number(wanted.value(QStringLiteral("safety_factor"))),
           number(lightest.value(QStringLiteral("displacement"))),
           number(wanted.value(QStringLiteral("max_displacement"))),
           std::isfinite(buckling) ? QString::number(buckling, 'g', 4) : QStringLiteral("none"))
      .arg(lightest.value(QStringLiteral("rounds")).toArray().size());
}

} // namespace mitcad::simulate
