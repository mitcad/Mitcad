// SPDX-License-Identifier: MIT
#pragma once

// The Add Tool / Edit Tool dialog of Tool Library… and Machines and Tools…
// (docs/cam.md "Standard tool libraries and tool cribs") for every tool, in
// tabs:
//
// - **Cutter**: the kind and the values of each kind (corner radius, point
//   or tip angle, tip diameter, a tap's pitch and tap drill, a thread
//   mill's pitch, a counterbore's pilot, a boring head's range…), the
//   name, diameter, flute length and flutes; a router bit's profile (no
//   bearing: CNC routers never run bearing bits); a lathe tool's nose
//   radius, width, thread angle and tip radius, holder size or bar
//   diameter and depth of cut. The tool's picture beside it, drawn again
//   as values change, and what the model refuses said there.
// - **Insert** (a turning tool or boring bar): the ISO insert and holder
//   codes, the angles and hand typed over them, the back angle; the
//   insert on its holder as the picture.
// - **Shaft**: the shank diameter and a neck.
// - **Holder**: the holder and the stick-out (a lathe tool's overhang).
// - **Cutting Data**: spindle speed, feed and plunge feed (all or none),
//   and a row of them per work material (a setup's Stock Material), from
//   the speeds and feeds calculator (Calculate…) or typed.
// - **Info**: tool material, vendor, part number and notes.
//
// Above the tabs a machine's tool has its number (a lathe's turret
// station), a lathe tool its own offset number and a live tool its holder
// on the turret. A crib entry's own values are marked, and Library Value
// puts the library tool's value back in a field (saved, it is the
// library's again). Values with no field are not kept; a kind with no
// fields here is kept with its values.

#include <functional>
#include <optional>
#include <utility>

#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QPointF>
#include <QPolygonF>
#include <QString>
#include <QStringList>
#include <QWidget>

class QPaintEvent;

namespace mitcad {

// A milling tool's picture: its revolved outline from the tip up (the
// `profile` of `cam_tool_shape`), mirrored about the axis, the flutes
// shaded.
class CamToolPicture : public QWidget {
public:
  explicit CamToolPicture(QWidget* parent = nullptr);
  void setProfile(QList<QPointF> profile, double fluteLength);
  // Its holder of the holder library (`cam_tool_shape`'s `tool_holder`
  // outline, `[r, h]` up from the holder's nose) drawn above the tool, its
  // nose `stickOut` above the tip; an empty outline draws none.
  void setHolder(QList<QPointF> holder, double stickOut);

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  QList<QPointF> m_profile;
  double m_flute = 0.0;
  QList<QPointF> m_holder;
  double m_stickOut = 0.0;
};

// A lathe tool's insert on its holder, from
// `cam_tool_shape`'s `outline` (`[x, z]` polygons from the controlled
// point): Z to the right and X up, the controlled point marked.
class CamInsertPicture : public QWidget {
public:
  explicit CamInsertPicture(QWidget* parent = nullptr);
  void setOutline(const QJsonObject& outline);
  // Whether the tool has insert and holder codes (a turning tool or boring
  // bar), for what is said when there is no outline.
  void setCoded(bool coded);

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  QPolygonF m_insert;
  QPolygonF m_holder;
  bool m_coded = true;
};

struct CamToolEditorOptions {
  QString title;          // "New Tool", "Add Tool", "Edit Tool"
  bool numbered = false;  // a machine's tool: its number above the tabs
  bool lathe = false;     // a lathe's tools: its kinds, turret station, offset
  bool mills = false;     // a lathe that mills: its live tools too
  bool library = false;   // a standard library's tool: milling and lathe kinds
  int number = 1;
  QList<int> taken;       // the numbers of the crib's other tools
  QStringList own;        // the fields a crib entry keeps as its own
  QJsonObject libraryTool; // its library tool as stored, for Library Value
  std::function<QJsonValue(const QJsonObject&)> query; // the model's
  // The machines the speeds and feeds calculator may work for (a label and
  // the machine as stored: spindle, max_feed, rigidity), and the cutting
  // group it starts at (what a setup's stock cuts like; empty: the first).
  QList<std::pair<QString, QJsonObject>> machines;
  QString material;
  // The design's materials with cutting values of their own (mitcad#7215),
  // id and name: a design's tool can have a row for them; empty in a
  // library's.
  QList<std::pair<QString, QString>> designMaterials;
  // The design's length unit, which the model reads a bare number in: the
  // sizes, the feeds and their labels are in it (mitcad#6456). The tool is
  // kept in mm and mm/min.
  QString lengthUnit = QStringLiteral("mm");
};

// `tool` as stored (empty: a new tool of the first kind) edited; the tool as
// `cam_tool_put` takes it, checked by the model (`cam_tool_shape`); none
// when cancelled.
std::optional<QJsonObject> editCamTool(QWidget* parent, const QJsonObject& tool, const CamToolEditorOptions& options);

// The speeds and feeds calculator for `tool` (as `cam_tool_put` takes it):
// its row for a work material (`{material, spindle_rpm, feed,
// plunge_feed}`) when Use is pressed; none when cancelled.
std::optional<QJsonObject> calculateCamToolRow(QWidget* parent, const QJsonObject& tool,
                                               const CamToolEditorOptions& options);

} // namespace mitcad
