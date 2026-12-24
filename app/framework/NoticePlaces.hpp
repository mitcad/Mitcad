// SPDX-License-Identifier: MIT
#pragma once

// The places of the model's notices (mitcad#1327, docs/ui-conventions.md
// "Messages and severity"): a notice's message says what is wrong without
// topological names; the faces, edges, vertices, points and sketch regions
// it is about are its `places` (core/model-api/src/reference/core.md, "Notices"), which the view
// paints while the pointer is over the notice (the command panel's message,
// a Timeline item, a Browser row, the message band, the Docked status line).
// The 3D Sketch Palette's rows (mitcad#1652) and a 3D sketch tool's snap
// (mitcad#1653) paint theirs the same way, with
// the application's own kinds besides the model's: `sketch_point` and
// `sketch_curve` ({sketch, name}: a point or curve of a sketch), `feature`
// ({name}: an Intersection Curve), `datum` ({name}: a construction point,
// mitcad#3999), an `occurrence` on a face, edge or
// vertex of another component's body, and `body` ({body, occurrence}: a
// whole body where the occurrence by uids places it; a Properties row's,
// mitcad#1816), and `segment` ({from, to}: a straight line between two
// points of the design; a Measure row's distance, mitcad#1979). A `point`,
// `segment` or `box` may name an `occurrence` (mitcad#5965): its numbers
// are then in that occurrence's component, placed where it puts it.
// Plain Qt Core.

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// The places of these notices (each one's `places`), each once, in order.
QJsonArray noticePlaces(const QJsonArray& notices);

// The messages of a result's notices of a level ("warning", "error"), in
// order; none where it has no notices.
QStringList noticeMessages(const QJsonObject& result, const QString& level);

// What a command panel says of a preview that built, in plain words: its
// warnings, then its information (how it was built, mitcad#1106, and what
// the panel points out while it is open, mitcad#1914). The report's own
// `infos` and `remarks` are not read: `infos` names faces and edges for
// agents and the log (mitcad#6159).
QStringList previewMessages(const QJsonObject& report);

// Places given by numbers in the coordinates of the component of
// `occurrence` (an occurrence path, "O1/O4"; empty for the root): each
// `point`, `segment` and `box` of `places` without an `occurrence` of its
// own gets that one, which the view's hover places it by
// (noticePlaceShape); the others as they are (mitcad#5965: the places of
// an Affected components row whose cut failed in a moved occurrence).
QJsonArray placesInOccurrence(const QJsonArray& places, const QString& occurrence);

// The places for the log: "face F7:fillet(E{…}) of F2.b0, point 1.000,2.000,3.000",
// "region r{…} of F1" (its sketch), "none" for no places.
QString placesText(const QJsonArray& places);

// The log's words for what a notice's hover paints, after "Notice hover
// highlighted: ": "<source>: <places> (<n> drawn)"; "(drawn when the job
// ends)" for a negative count, a hover while a job computes the model,
// which is not read then (mitcad#1600); "none" for no places.
QString noticeHoverText(const QString& source, const QJsonArray& places, int drawn);

// Which feature's notice places a message under the pointer paints
// (mitcad#1609): the message band's text or stub and the Docked status
// line remember the feature they last gave, so that a message shown in
// place of the hovered one (undo, another feature's warning, a job that
// ends) gives its own feature, or none, without the pointer moving. A
// message about no feature may carry its places itself (mitcad#3273: a
// CAM operation's refusal, MessageEntry::places): those are given then.
class NoticeHover {
public:
  // The pointer is over the message (`over`), which is about `shown` (a
  // feature's uid; empty for none) or names `places` itself. True when
  // what is painted changed: feature() and places() are then to be given
  // (places() when it has any, else feature(); both empty: none).
  bool update(bool over, const QString& shown, const QJsonArray& places = QJsonArray()) {
    const QString next = over ? shown : QString();
    const QJsonArray nextPlaces = over ? places : QJsonArray();
    if (next == m_feature && nextPlaces == m_places) {
      return false;
    }
    m_feature = next;
    m_places = nextPlaces;
    return true;
  }
  const QString& feature() const { return m_feature; }
  const QJsonArray& places() const { return m_places; }

private:
  QString m_feature;
  QJsonArray m_places;
};

} // namespace mitcad
