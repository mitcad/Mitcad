// SPDX-License-Identifier: MIT
// Show Surrounding Bodies (mitcad#3114, GitHub mitcad/Mitcad#989;
// app/COMMANDS.md "Show Surrounding Bodies"): the hidden bodies within
// 1 mm of a right-clicked body occurrence shown for a while, each clicked
// body with a toggle of its own. The design's visibility (light bulbs,
// isolation) is never changed: the 3D view draws a body the design hides
// while a toggle that is on shows it (MainWindow::displayBodies).
//
// Plain Qt Core, read by the unit test surrounding_reveals.
#pragma once

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad {

// A body where an occurrence places it: its uid and the occurrence's path
// by ids ("O1/O4"; empty for a body of the root).
struct PlacedBody {
  QString body;
  QString occurrence;

  bool operator==(const PlacedBody& other) const { return body == other.body && occurrence == other.occurrence; }
  bool operator!=(const PlacedBody& other) const { return !(*this == other); }
};

// A body the surrounding_bodies query lists (reference/app-and-agents.md, "Surrounding
// bodies"): where it is placed, and whether the design shows it (its own
// light bulb and its parents').
struct NearBody {
  PlacedBody placed;
  bool visible = true;
  double distance = 0.0;
};

// The bodies of a surrounding_bodies answer, in its order; none for an
// answer without them.
QVector<NearBody> nearBodiesOf(const QJsonObject& answer);

// The toggles that are on, each with the bodies it shows. A body two
// toggles show stays shown until both are off.
class SurroundingReveals {
public:
  bool isEmpty() const { return m_reveals.isEmpty(); }
  int count() const { return static_cast<int>(m_reveals.size()); }
  // The toggle of this clicked body is on.
  bool isActive(const PlacedBody& anchor) const;
  // The bodies its toggle shows; none while it is off.
  QVector<PlacedBody> shownBy(const PlacedBody& anchor) const;
  // A toggle that is on shows this body.
  bool isShown(const QString& body, const QString& occurrence) const;
  // Turns the anchor's toggle on with the bodies near it that the design
  // hides (a body given twice, or the anchor itself, counted once or not
  // at all). None to show turns nothing on: false.
  bool turnOn(const PlacedBody& anchor, const QVector<PlacedBody>& hidden);
  // Turns the anchor's toggle off; the bodies no other toggle shows any
  // more, which the view hides again. Nothing for a toggle that is off.
  QVector<PlacedBody> turnOff(const PlacedBody& anchor);
  // Every toggle off (another design's window state, a closed document).
  void clear() { m_reveals.clear(); }

private:
  struct Reveal {
    PlacedBody anchor;
    QVector<PlacedBody> shown;
  };
  QVector<Reveal> m_reveals;
};

} // namespace mitcad
