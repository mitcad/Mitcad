// SPDX-License-Identifier: MIT
// The cutting groups (mitcad#7215, docs/cam.md "What a material cuts like"):
// what the speeds and feeds calculator's table, the tools' Cutting Data rows
// and the shop's Cutting Data tab have their numbers for. A material cuts
// like one of them (Material Library's Cuts Like); a stock material is never
// chosen from them. Plain Qt Core.
#pragma once

#include <utility>

#include <QList>
#include <QString>

namespace mitcad::cam {

// Each group's word (`core/cam/src/cutting_data.rs`) and its name, in the
// calculator's order.
QList<std::pair<QString, QString>> cuttingGroups();
// A group's name; the word itself for one this MitCad does not know.
QString cuttingGroupName(const QString& word);

} // namespace mitcad::cam
