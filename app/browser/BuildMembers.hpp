// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// BUILD parts deleted as members (mitcad#1811, mitcad#1820): the Browser's
// Delete and Delete Component take a BUILD part away with build_remove,
// which removes the holes and fasteners the part added along with it.

// Each BUILD part of the model's build_parts answer: its component, with the
// component of the part that added it (a connector's fastener), or an empty
// text for one nothing added.
QHash<QString, QString> buildPartAdders(const QJsonArray& parts);

// The build_remove commands that delete these BUILD parts' components, in
// their order, each once. A part whose adder is among them is left out: its
// adder's build_remove takes it, and one of its own after that would find
// it gone and be refused, undoing the whole delete (mitcad#1843). Only the
// adder itself takes it, as build_remove takes only what that part added:
// a part whose adder is itself left to its own adder keeps its command.
QJsonArray buildRemoveCommands(const QStringList& components, const QHash<QString, QString>& adders);

// A frame along sketch lines (mitcad#5579) as build_parts lists it
// (mitcad#5893): deleted whole, its profiles, joints, features, timeline
// group and own component in one build_remove with `set`.
struct BuildLineFrame {
  QString lead;        // its first profile, whose record keeps the frame
  QString component;   // its own component; empty when it has none
  QString name;        // Frame 1, ...
  QStringList members; // its profiles' components, in the order of their lines
  QStringList parts;   // their derived part features
};

// The frames along sketch lines of the model's build_parts answer (rows of
// `frame_kind` `lines`), by their leads in the answer's order.
QVector<BuildLineFrame> buildLineFrames(const QJsonArray& parts);

// The frame a component is a profile of, or the own component of; null for
// none.
const BuildLineFrame* buildLineFrameOf(const QVector<BuildLineFrame>& frames, const QString& component);

// The frames every profile of which is deleted with `features`: each
// profile's derived part among them (the frame's timeline group selected
// whole, its Delete Frame). A frame with only some of its profiles there is
// not: those profiles go one by one, as before.
QVector<BuildLineFrame> wholeLineFrames(const QVector<BuildLineFrame>& frames, const QStringList& features);

// The build_remove that deletes a frame whole: its lead with `set`.
QJsonObject buildRemoveFrameCommand(const BuildLineFrame& frame);

} // namespace mitcad
