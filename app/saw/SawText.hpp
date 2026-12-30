// SPDX-License-Identifier: MIT
// What the files of the Saw tab's tools share with each other alone.
#pragma once

#include <QCoreApplication>
#include <QJsonObject>
#include <QString>

namespace mitcad {

class DocumentHost;

namespace saw {

// Their texts in the context SawTools, where lupdate records them too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(SawTools)
};

// The model's refusal of the last command in the status bar; nothing when
// it was cancelled.
void showRefusal(DocumentHost& host);
// What a plan laid out takes, or its warnings, in the status bar.
void tellPlan(DocumentHost& host, const QJsonObject& plan);

} // namespace saw
} // namespace mitcad
