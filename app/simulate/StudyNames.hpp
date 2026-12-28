// SPDX-License-Identifier: MIT
// The default names of new simulation studies (mitcad#5947, mitcad#7166):
// "Static1", "ThermalStress1", "Aircraft1". Plain Qt Core, read by the unit
// test study_names.
#pragma once

#include <QJsonArray>
#include <QString>

namespace mitcad::simulate {

// The word a new study of the kind (as the model writes it) is named by, as
// the app calls the study, without spaces: "ThermalStress" for
// "thermal_stress", "Aircraft" for "aerodynamics", "DropTest" for "drop". The
// model names a study added without a name by the same words
// (Document::next_simulation_name).
QString studyNameStem(const QString& kind);

// The word and the first number none of the studies (their file form) has:
// "Thermal2" when Thermal1 exists.
QString nextStudyName(const QString& kind, const QJsonArray& studies);

} // namespace mitcad::simulate
