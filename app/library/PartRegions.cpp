// SPDX-License-Identifier: MIT
#include "PartRegions.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QLocale>
#include <QSettings>
#include <QtGlobal>

namespace mitcad {
namespace {

const QString kStandardsKey = QStringLiteral("partPicker/standards");

// The choice of this name, else `other`.
StandardsShown standardsNamed(const QString& name, StandardsShown other) {
  for (const StandardsShown one : allStandards()) {
    if (name == standardsName(one)) {
      return one;
    }
  }
  return other;
}

} // namespace

const QList<StandardsShown>& allStandards() {
  static const QList<StandardsShown> all{StandardsShown::Europe, StandardsShown::NorthAmerica, StandardsShown::Korea,
                                         StandardsShown::Japan,  StandardsShown::China,        StandardsShown::India,
                                         StandardsShown::All};
  return all;
}

QString standardsName(StandardsShown shown) {
  switch (shown) {
  case StandardsShown::Europe:
    return QStringLiteral("europe");
  case StandardsShown::NorthAmerica:
    return QStringLiteral("north_america");
  case StandardsShown::Korea:
    return QStringLiteral("korea");
  case StandardsShown::Japan:
    return QStringLiteral("japan");
  case StandardsShown::China:
    return QStringLiteral("china");
  case StandardsShown::India:
    return QStringLiteral("india");
  case StandardsShown::All:
    break;
  }
  return QStringLiteral("all");
}

QString standardsLabel(StandardsShown shown) {
  switch (shown) {
  case StandardsShown::Europe:
    return QCoreApplication::translate("PartRegions", "Europe");
  case StandardsShown::NorthAmerica:
    return QCoreApplication::translate("PartRegions", "North America");
  case StandardsShown::Korea:
    return QCoreApplication::translate("PartRegions", "Korea");
  case StandardsShown::Japan:
    return QCoreApplication::translate("PartRegions", "Japan");
  case StandardsShown::China:
    return QCoreApplication::translate("PartRegions", "China");
  case StandardsShown::India:
    return QCoreApplication::translate("PartRegions", "India");
  case StandardsShown::All:
    break;
  }
  //: The standards of every region, in the component picker's Standards filter.
  return QCoreApplication::translate("PartRegions", "All");
}

QStringList standardsRegionsOf(const QJsonValue& regions) {
  QStringList out;
  const QJsonArray list = regions.toArray();
  for (const QJsonValue& one : list) {
    if (!one.toString().isEmpty()) {
      out << one.toString();
    }
  }
  return out;
}

bool standardsShow(StandardsShown shown, const QStringList& regions) {
  return shown == StandardsShown::All || regions.isEmpty() || regions.contains(QLatin1String("international")) ||
         regions.contains(standardsName(shown));
}

QList<StandardsShown> standardsOffered(const QList<QStringList>& regions, StandardsShown inUse) {
  QList<StandardsShown> offered;
  for (const StandardsShown one : allStandards()) {
    const QString name = standardsName(one);
    if (one == StandardsShown::All || one == inUse ||
        std::any_of(regions.cbegin(), regions.cend(), [&name](const QStringList& own) { return own.contains(name); })) {
      offered << one;
    }
  }
  return offered;
}

StandardsShown standardsOfCountry(const QString& locale) {
  // The members of the European standards bodies and the other countries of
  // Europe, by their codes.
  static const QStringList europe =
      QStringLiteral("AD AL AT AX BA BE BG BY CH CY CZ DE DK EE ES FI FO FR GB GG GI GR HR HU IE IM IS IT JE LI LT LU "
                     "LV MC MD ME MK MT NL NO PL PT RO RS RU SE SI SJ SK SM TR UA VA XK")
          .split(QLatin1Char(' '));
  // "fi_FI", "sr_Cyrl_RS", "fi_FI.UTF-8".
  const QString name = locale.section(QLatin1Char('.'), 0, 0).section(QLatin1Char('@'), 0, 0);
  const qsizetype at = std::max(name.lastIndexOf(QLatin1Char('_')), name.lastIndexOf(QLatin1Char('-')));
  const QString country = at < 0 ? QString() : name.mid(at + 1).toUpper();
  if (europe.contains(country)) {
    return StandardsShown::Europe;
  }
  if (country == QLatin1String("US") || country == QLatin1String("CA") || country == QLatin1String("MX")) {
    return StandardsShown::NorthAmerica;
  }
  if (country == QLatin1String("KR")) {
    return StandardsShown::Korea;
  }
  if (country == QLatin1String("JP")) {
    return StandardsShown::Japan;
  }
  if (country == QLatin1String("CN")) {
    return StandardsShown::China;
  }
  return country == QLatin1String("IN") ? StandardsShown::India : StandardsShown::All;
}

StandardsShown standardsOfSystem() {
  return standardsNamed(qEnvironmentVariable("MITCAD_STANDARDS_REGION"),
                        standardsOfCountry(QLocale::system().name()));
}

StandardsShown savedStandards(StandardsShown start) {
  return standardsNamed(QSettings().value(kStandardsKey).toString(), start);
}

bool saveStandards(StandardsShown shown) {
  QSettings settings;
  if (settings.value(kStandardsKey).toString() == standardsName(shown)) {
    return false;
  }
  settings.setValue(kStandardsKey, standardsName(shown));
  return true;
}

QString placedStandardsRegion() {
  const StandardsShown shown = savedStandards();
  return shown == StandardsShown::All || shown == StandardsShown::Europe ? QString() : standardsName(shown);
}

PartsListing underFilters(const QStringList& systems, const QList<QStringList>& regions, UnitsShown units,
                          StandardsShown standards) {
  PartsListing listing;
  for (qsizetype i = 0; i < systems.size(); ++i) {
    const bool byUnits = !unitsShow(units, systems.at(i));
    const bool byStandards = !standardsShow(standards, regions.value(i));
    listing.byUnits += byUnits ? 1 : 0;
    listing.byStandards += byStandards ? 1 : 0;
    if (byUnits || byStandards) {
      ++listing.hidden;
    } else {
      listing.shown << static_cast<int>(i);
    }
  }
  return listing;
}

QString regionStandard(const QJsonArray& standards, const QJsonObject& regionsByStandard, StandardsShown shown) {
  if (shown == StandardsShown::All || shown == StandardsShown::Europe) {
    return {};
  }
  const QString region = standardsName(shown);
  for (qsizetype i = 0; i < standards.size(); ++i) {
    const QString name = standards.at(i).toString();
    if (standardsRegionsOf(regionsByStandard.value(name.trimmed())).contains(region)) {
      return i == 0 ? QString() : name;
    }
  }
  return {};
}

QString regionStandardOfRow(const QJsonObject& component, const QString& row, StandardsShown shown) {
  const QJsonArray rows = component.value(QStringLiteral("configurations"))
                              .toObject()
                              .value(QStringLiteral("rows"))
                              .toArray();
  for (const QJsonValue& value : rows) {
    const QJsonObject one = value.toObject();
    if (!row.isEmpty() && one.value(QStringLiteral("name")).toString() == row) {
      return regionStandard(one.value(QStringLiteral("standards")).toArray(),
                            component.value(QStringLiteral("regions_by_standard")).toObject(), shown);
    }
  }
  return {};
}

} // namespace mitcad
