// SPDX-License-Identifier: MIT
// The default names of new simulation studies (mitcad#7166,
// simulate/StudyNames.hpp): each kind's word as the app calls the study, the
// same as the model's (its test new_studies_are_named_as_the_app_calls_them),
// and the first free number beside studies with former names.
#include "UnitTests.hpp"
#include "simulate/StudyNames.hpp"

#include <cstdio>
#include <initializer_list>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "study_names.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

QJsonArray named(std::initializer_list<const char*> names) {
  QJsonArray studies;
  for (const char* name : names) {
    studies.append(QJsonObject{{QStringLiteral("name"), QString::fromLatin1(name)}});
  }
  return studies;
}

} // namespace

int studyNamesTests() {
  failures = 0;
  const std::pair<const char*, const char*> kinds[] = {
      {"static", "Static1"},
      {"modal", "Modal1"},
      {"buckling", "Buckling1"},
      {"thermal", "Thermal1"},
      {"thermal_stress", "ThermalStress1"},
      {"nonlinear", "Nonlinear1"},
      {"topology", "Topology1"},
      {"print_strength", "PrintStrength1"},
      {"propeller", "Propeller1"},
      {"wind_turbine", "WindTurbine1"},
      {"fan", "Fan1"},
      {"pump", "Pump1"},
      {"airflow", "ExternalFlow1"},
      {"aerodynamics", "Aircraft1"},
      {"fatigue", "Fatigue1"},
      {"vibration", "Vibration1"},
      {"drop", "DropTest1"},
      {"cooling", "Cooling1"},
      {"loudspeaker", "Loudspeaker1"}};
  for (const auto& [kind, name] : kinds) {
    const QString found = nextStudyName(QString::fromLatin1(kind), QJsonArray());
    if (found != QLatin1String(name)) {
      std::fprintf(stderr, "study_names.cpp: %s is named %s\n", kind, qPrintable(found));
      ++failures;
    }
  }
  // Studies of the former names keep them and take none of the new numbers.
  const QJsonArray studies = named({"Aerodynamics1", "Drop1", "Aircraft1", "Thermal1", "Thermal3"});
  CHECK(nextStudyName(QStringLiteral("aerodynamics"), studies) == QStringLiteral("Aircraft2"));
  CHECK(nextStudyName(QStringLiteral("drop"), studies) == QStringLiteral("DropTest1"));
  CHECK(nextStudyName(QStringLiteral("thermal"), studies) == QStringLiteral("Thermal2"));
  return failures;
}
MITCAD_UNIT_TEST(studyNamesTests);
