// SPDX-License-Identifier: MIT
// A topology study's shape and design iterations in words (mitcad#6973,
// app/command-notes/simulate-range-and-estimate-texts.md): the legend's title,
// Optimization History's lines and what the voxels change. Each is one whole
// sentence of the catalogues, with places for numbers and values with their
// units only. Plain Qt Core; read by the unit test optimized_shape_text.
#pragma once

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::simulate {

struct Units;

// The legend's title: "Optimized shape, iteration 12" while a solve goes on,
// "Optimized shape" for the final one (`iteration` 0).
QString topologyShapeTitle(int iteration);

// "12: compliance 1230 N·mm, volume 35.2 %", the compliance and the volume
// with their units.
QString topologyHistoryLine(int iteration, const QString& compliance, const QString& volume);

// The same with a stress limit: "12: compliance 1230 N·mm, volume 35.2 %,
// stress 118 MPa of 125 MPa".
QString topologyStressHistoryLine(int iteration, const QString& compliance, const QString& volume,
                                  const QString& stress, const QString& limit);

// What the voxels change (mitcad#6634), a sentence each, from the `topology`
// of simulation_results with any target: the flat wall whose thickness they
// round the most, holes and gaps thinner than a voxel, which the shape fills,
// and an overhang held at another angle than asked. Empty: nothing to tell.
QStringList topologyVoxelLines(const QJsonObject& topology, const Units& units);

} // namespace mitcad::simulate
