// SPDX-License-Identifier: MIT
// The Simulate workspace's labels in the 3D view (mitcad#6074;
// app/simulate/README.md "Labels and the legend"): the lowest and highest
// value's, the probes', an arrow's or a marked point's caption and the
// wind's. Each is a small card in the application's font, painted into an
// image once and drawn by the view over the bodies (view/ViewCard.hpp), at
// its size on the screen, beside the point it names: no body or arrow hides
// it. The sides are chosen by view/ViewLabelPlace.hpp, again where the camera
// comes to rest. The point's own mark, a dot or a ring, is drawn the same way:
// a marker with a depth would be cut in half by the surface it lies on, and
// not be seen at all on the body's far side.
#pragma once

#include <array>
#include <cstddef>
#include <functional>
#include <vector>

#include <QColor>
#include <QObject>
#include <QRectF>
#include <QSizeF>
#include <QString>

#include <AIS_InteractiveContext.hxx>
#include <gp_Pnt.hxx>

#include "ViewCard.hpp"
#include "ViewLabelPlace.hpp"

namespace mitcad {

class OcctViewer;

struct ViewLabel {
  QString text;        // may have several lines
  gp_Pnt at;           // the point it names
  bool arrow = false;  // it is an arrow's, which goes from `from` to `at`
  gp_Pnt from;
  ViewMark mark = ViewMark::None; // drawn at the point, in `markColor`
  QColor markColor;
};

class ViewLabels : public QObject {
public:
  // What the labels belong to: they are given and hidden together.
  // Reading is the node under the pointer (mitcad#8205).
  enum class Group { Results, Scene, Glyphs, Reading };

  // `changed`: the view must draw again.
  ViewLabels(OcctViewer* viewer, occ::handle<AIS_InteractiveContext> context, std::function<void()> changed);

  // The group's labels in place of those before; one without a text is left
  // out.
  void setLabels(Group group, std::vector<ViewLabel> labels);
  // Whether the group's labels are drawn (they are at first).
  void setShown(Group group, bool shown);
  // Where the legend lies: the labels keep off it where they can.
  void setLegend(const QRectF& legend);
  const QRectF& legend() const { return m_legend; }
  // The labels drawn, but the results' (a report's picture draws its own,
  // mitcad#6974) and the reading, which no picture keeps; every card taken out of the view while such a picture is
  // rendered, and put back after it.
  std::vector<ViewLabel> shownBesideResults() const;
  void takeOut();
  void putBack();

private:
  struct Entry {
    ViewLabel label;
    occ::handle<ViewCard> card;
    QSizeF size;                       // the card's, with its border
    QString painted;                   // the text the card's image has
    LabelSide side = LabelSide::Right; // where the image's origin is
    bool placed = false;
    occ::handle<ViewCard> mark; // null: the point has none
    ViewMark paintedMark = ViewMark::None;
    QColor paintedColor;
  };
  static constexpr std::size_t kGroups = 4;

  // Paints the cards whose text, font or pixel ratio changed, and gives
  // each its side and its place. True when a card changed.
  bool lay();
  void paint(Entry& entry);
  void paintMark(Entry& entry);
  // Shows the card at the point, under the legend, which is in the same layer.
  void show(const occ::handle<ViewCard>& card, const gp_Pnt& at);
  void follow();

  OcctViewer* m_viewer;
  occ::handle<AIS_InteractiveContext> m_context;
  std::function<void()> m_changed;
  std::array<std::vector<Entry>, kGroups> m_entries;
  std::array<bool, kGroups> m_shown{{true, true, true, true}};
  QRectF m_legend;
  qreal m_ratio = 0.0;
  qint64 m_paletteKey = 0;
  QString m_font;
  QString m_logged;
};

} // namespace mitcad
