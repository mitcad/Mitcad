// SPDX-License-Identifier: MIT
#include "ManufacturingServices.hpp"

#include <QCoreApplication>

namespace mitcad {

const QVector<ManufacturingService>& manufacturingServices() {
  // JLCCNC's quote pages, as they said on 22.12.2026: STEP, STP, DWG, DXF,
  // PDF, Zip and Rar files under 100 MB (counted here as 100 million bytes,
  // the smaller reading). It has no ordering interface for programs, so the
  // upload is the user's.
  static const QVector<ManufacturingService> services{
      {"make.send_to_jlccnc", QT_TRANSLATE_NOOP("ManufacturingService", "Send to JLCCNC…"),
       QT_TRANSLATE_NOOP("ManufacturingService", "Packs the selected bodies for a machining quote and opens its page"),
       "JLCCNC", ManufacturingService::Process::Machining, "https://jlccnc.com/cnc-machining-quote", "step,pdf",
       100'000'000},
      {"sheet.send_to_jlccnc", QT_TRANSLATE_NOOP("ManufacturingService", "Send to JLCCNC Sheet Metal…"),
       QT_TRANSLATE_NOOP("ManufacturingService", "Packs the selected sheets for a sheet metal quote and opens its page"),
       "JLCCNC", ManufacturingService::Process::SheetMetal, "https://jlccnc.com/sheet-metal-quote", "step,dxf,pdf",
       100'000'000},
  };
  return services;
}

const ManufacturingService* manufacturingServiceOf(const QString& command) {
  for (const ManufacturingService& service : manufacturingServices()) {
    if (command == QLatin1String(service.command)) {
      return &service;
    }
  }
  return nullptr;
}

QString ManufacturingService::displayName() const {
  return QCoreApplication::translate("ManufacturingService", name);
}

QString ManufacturingService::displayTooltip() const {
  return QCoreApplication::translate("ManufacturingService", tooltip);
}

QStringList ManufacturingService::formatList() const {
  return QString::fromLatin1(formats).split(QLatin1Char(','), Qt::SkipEmptyParts);
}

QString ManufacturingService::processKey() const {
  return process == Process::SheetMetal ? QStringLiteral("sheet_metal") : QStringLiteral("machining");
}

} // namespace mitcad
