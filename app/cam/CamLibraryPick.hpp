// SPDX-License-Identifier: MIT
// The Setup panel's "From Machine Library…" and an operation panel's
// "From Tool Library…" (ML3): a library machine or a standard library's
// tool picked and copied into the design, the tool (ticked) into the
// machine's tool crib in its library too.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include <functional>

class QWidget;

namespace mitcad::campick {

struct Host {
  std::function<QJsonValue(const QJsonObject&)> query;
  std::function<bool(const QJsonObject&, QJsonObject*)> run;
  std::function<QString()> lastError;
  std::function<QString(double)> lengthText; // millimetres in the design's unit
  QString projectFolder;
};

// A library machine chosen and copied with its tools into the design (a
// free id when the design has that one); the design's machine id, empty
// when cancelled or refused (said).
QString machineFromLibrary(QWidget* parent, const Host& host, const QJsonArray& designMachines);

// A standard library's tool chosen (only those `fits` takes), numbered,
// added to the design's machine `machine` (`cam_machines`' entry) and,
// when ticked, to that machine's tool crib in its library first; its
// number, 0 when cancelled or refused (said).
int toolFromLibrary(QWidget* parent, const Host& host, const QJsonObject& machine,
                    const std::function<bool(const QJsonObject&)>& fits);

} // namespace mitcad::campick
