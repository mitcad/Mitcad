// SPDX-License-Identifier: MIT
#include "CuttingGroups.hpp"

#include <QCoreApplication>

namespace mitcad::cam {

QList<std::pair<QString, QString>> cuttingGroups() {
  return {
      {QStringLiteral("steel_1040"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Steel 1040")},
      {QStringLiteral("steel_4140"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Alloy steel 4140")},
      {QStringLiteral("stainless_304"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Stainless 304")},
      {QStringLiteral("stainless_316"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Stainless 316")},
      {QStringLiteral("aluminium_6061"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Aluminum 6061")},
      {QStringLiteral("aluminium_7075"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Aluminum 7075")},
      {QStringLiteral("brass_c360"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Brass C360")},
      {QStringLiteral("copper_c110"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Copper C110")},
      {QStringLiteral("plastic"),
       QCoreApplication::translate("mitcad::CamMachinesDialog", "Plastic (POM, nylon, PE)")},
      {QStringLiteral("softwood"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Softwood")},
      {QStringLiteral("hardwood"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Hardwood")},
      {QStringLiteral("mdf"), QCoreApplication::translate("mitcad::CamMachinesDialog", "MDF")},
      {QStringLiteral("plywood"), QCoreApplication::translate("mitcad::CamMachinesDialog", "Plywood")},
      {QStringLiteral("titanium_6al4v"),
       QCoreApplication::translate("mitcad::CamMachinesDialog", "Titanium 6Al-4V")},
      {QStringLiteral("cast_iron_gray"),
       QCoreApplication::translate("mitcad::CamMachinesDialog", "Gray cast iron")},
  };
}

QString cuttingGroupName(const QString& word) {
  for (const auto& [group, name] : cuttingGroups()) {
    if (group == word) {
      return name;
    }
  }
  return word;
}

} // namespace mitcad::cam
