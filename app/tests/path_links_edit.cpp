// SPDX-License-Identifier: MIT
// Paths along curves of another component in the Pipe, Sweep and Loft
// panels (mitcad#5438, mitcad#5456; commands/PathLinks.hpp). A Loft's rail
// or centre line picked on a linked skeleton's curve is written with its
// link from the occurrence it was picked at, as a Pipe's path is; the active
// component's own curves and edges write none. An edited Loft puts the
// picks back where their links were made, so that it is written again as
// saved. An edited Sweep whose auxiliary curve (a frame the panel keeps
// without showing) is another component's keeps that curve's link. The
// Surface Loft's rails and centre line and the Surface Sweep's path and
// frame alike (mitcad#5487).
#include "UnitTests.hpp"
#include "commands/PathLinks.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "path_links_edit.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::SelectionItem;
using mitcad::SelectKind;
using mitcad::Selection;
using namespace mitcad::cmd;

// The design: the root (C0) holds the skeleton's link Skeleton:1 (O1,
// component C1) and Part:1 (O2, component C2).
QString componentOf(const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return QStringLiteral("C0");
  }
  if (occurrence == QStringLiteral("O1")) {
    return QStringLiteral("C1");
  }
  if (occurrence == QStringLiteral("O2")) {
    return QStringLiteral("C2");
  }
  return QString();
}

// The skeleton's spline (a curve feature) picked at `occurrence`.
SelectionItem spline(const QString& occurrence) {
  return SelectionItem{SelectKind::Feature, QStringLiteral("F12"), QString(), QStringLiteral("other"), occurrence};
}

QJsonObject link(const QString& source, const QString& target = QString()) {
  QJsonObject object{{QStringLiteral("source"), source}};
  if (!target.isEmpty()) {
    object.insert(QStringLiteral("target"), target);
  }
  return object;
}

void keyTests() {
  CHECK(pathLinkKey(QJsonObject{{QStringLiteral("feature"), QStringLiteral("F5")}}) == QStringLiteral("F5"));
  CHECK(pathLinkKey(QJsonObject{{QStringLiteral("spatial_sketch"), QStringLiteral("F8")},
                                {QStringLiteral("curves"), QJsonArray{QStringLiteral("c4")}}}) ==
        QStringLiteral("F8"));
  CHECK(pathLinkKey(QJsonObject{{QStringLiteral("sketch"), QStringLiteral("F3")},
                                {QStringLiteral("curves"), QJsonArray{QStringLiteral("c1")}}}) ==
        QStringLiteral("F3"));
  CHECK(pathLinkKey(QJsonObject{{QStringLiteral("sketch"), QStringLiteral("F3")},
                                {QStringLiteral("curve"), QStringLiteral("c1")}}) == QStringLiteral("F3"));
  // Edges, fixed curves: no link.
  CHECK(pathLinkKey(QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                                {QStringLiteral("edges"), QJsonArray{QStringLiteral("e1")}}})
            .isEmpty());
  CHECK(pathLinkKey(QJsonObject{{QStringLiteral("fixed_curves"), QJsonArray()}}).isEmpty());
  CHECK(pathLinkKey(QJsonValue()).isEmpty());
}

void pickTests() {
  // A Loft in the root along the skeleton's spline picked at Skeleton:1.
  QJsonObject links;
  addPickLinks(Selection{spline(QStringLiteral("O1"))}, QStringLiteral("C0"), QString(), componentOf, links);
  CHECK(links == (QJsonObject{{QStringLiteral("F12"), link(QStringLiteral("O1"))}}));
  // In Part, active and seen at Part:1: linked to it.
  links = QJsonObject();
  addPickLinks(Selection{spline(QStringLiteral("O1"))}, QStringLiteral("C2"), QStringLiteral("O2"), componentOf,
               links);
  CHECK(links == (QJsonObject{{QStringLiteral("F12"), link(QStringLiteral("O1"), QStringLiteral("O2"))}}));
  // A second rail along the same curve: one link.
  addPickLinks(Selection{spline(QStringLiteral("O1"))}, QStringLiteral("C2"), QStringLiteral("O2"), componentOf,
               links);
  CHECK(links.size() == 1);
  // The active component's own curves and sketches, edges and an
  // occurrence that leads nowhere: none.
  QJsonObject own;
  const Selection mine{
      spline(QString()),
      SelectionItem{SelectKind::SketchCurve, QStringLiteral("F3"), QStringLiteral("c1"), QStringLiteral("line"),
                    QString()},
      SelectionItem{SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("e1"), QStringLiteral("line"),
                    QStringLiteral("O1")},
      SelectionItem{SelectKind::Feature, QStringLiteral("F20"), QString(), QStringLiteral("other"),
                    QStringLiteral("O9")}};
  addPickLinks(mine, QStringLiteral("C0"), QString(), componentOf, own);
  CHECK(own.isEmpty());
  // A sketch curve of the skeleton's 3D sketch: its sketch linked.
  QJsonObject curves;
  addPickLinks(Selection{SelectionItem{SelectKind::SketchCurve, QStringLiteral("F8"), QStringLiteral("c4"),
                                       QStringLiteral("line"), QStringLiteral("O1")}},
               QStringLiteral("C0"), QString(), componentOf, curves);
  CHECK(curves == (QJsonObject{{QStringLiteral("F8"), link(QStringLiteral("O1"))}}));
}

void editTests() {
  // A saved Loft in Part along the spline: its picks as the definition
  // gives them, in no occurrence, go back to Skeleton:1 and write the same
  // links again.
  const QJsonObject saved{{QStringLiteral("F12"), link(QStringLiteral("O1"), QStringLiteral("O2"))}};
  Selection picks{spline(QString())};
  CHECK(relinkPicks(picks, saved));
  CHECK(picks.value(0).occurrence == QStringLiteral("O1"));
  QJsonObject written;
  addPickLinks(picks, QStringLiteral("C2"), QStringLiteral("O2"), componentOf, written);
  CHECK(written == saved);
  // A path of its own: nothing changes.
  Selection own{SelectionItem{SelectKind::SketchCurve, QStringLiteral("F3"), QStringLiteral("c1"),
                              QStringLiteral("line"), QString()}};
  CHECK(!relinkPicks(own, saved));
  CHECK(own.value(0).occurrence.isEmpty());
}

void frameTests() {
  // A Sweep along the spline whose auxiliary curve is the skeleton's 3D
  // sketch's line c5, both linked, as made through the API.
  const QJsonObject frame{{QStringLiteral("type"), QStringLiteral("auxiliary")},
                          {QStringLiteral("curve"), QJsonObject{{QStringLiteral("spatial_sketch"), QStringLiteral("F8")},
                                                                {QStringLiteral("curves"),
                                                                 QJsonArray{QStringLiteral("c5")}}}}};
  const QJsonObject saved{{QStringLiteral("F12"), link(QStringLiteral("O1"))},
                          {QStringLiteral("F8"), link(QStringLiteral("O1"))}};
  // Edited: the path's link from its pick, the auxiliary curve's kept.
  Selection path{spline(QString())};
  relinkPicks(path, saved);
  QJsonObject written;
  addPickLinks(path, QStringLiteral("C0"), QString(), componentOf, written);
  addFrameLink(frame, saved, written);
  CHECK(written == saved);
  // A frame along a curve of its own, a Frenet frame, no frame: nothing
  // added.
  QJsonObject none;
  addFrameLink(QJsonObject{{QStringLiteral("type"), QStringLiteral("auxiliary")},
                           {QStringLiteral("curve"), QJsonObject{{QStringLiteral("feature"), QStringLiteral("F30")}}}},
               saved, none);
  addFrameLink(QJsonObject{{QStringLiteral("type"), QStringLiteral("frenet")}}, saved, none);
  addFrameLink(QJsonObject(), saved, none);
  CHECK(none.isEmpty());
  // A link the picks wrote stays as they wrote it.
  QJsonObject picked{{QStringLiteral("F8"), link(QStringLiteral("O1"), QStringLiteral("O2"))}};
  addFrameLink(frame, saved, picked);
  CHECK(picked.value(QStringLiteral("F8")).toObject() == link(QStringLiteral("O1"), QStringLiteral("O2")));
}

// The Surface Loft and Surface Sweep panels (mitcad#5487): a surface
// loft's rails and centre line, and a surface sweep's path, link as the
// solid panels' do; a free edge of a surface body links nothing; an edited
// surface sweep's frame is written again with its auxiliary curve's link
// while it stays perpendicular.
void surfaceTests() {
  // A surface loft in Part (seen at Part:1) with two rails: the
  // skeleton's spline picked at Skeleton:1 and a free edge of a surface
  // body of Part's own; and its centre line along the same spline.
  const SelectionItem freeEdge{SelectKind::Edge, QStringLiteral("F7.b0"), QStringLiteral("open:0"),
                               QStringLiteral("line"), QString()};
  QJsonObject links;
  addPickLinks(Selection{spline(QStringLiteral("O1"))}, QStringLiteral("C2"), QStringLiteral("O2"), componentOf,
               links);
  addPickLinks(Selection{freeEdge}, QStringLiteral("C2"), QStringLiteral("O2"), componentOf, links);
  addPickLinks(Selection{spline(QStringLiteral("O1"))}, QStringLiteral("C2"), QStringLiteral("O2"), componentOf,
               links);
  const QJsonObject saved{{QStringLiteral("F12"), link(QStringLiteral("O1"), QStringLiteral("O2"))}};
  CHECK(links == saved);
  // Edited: each rail's picks back where they were picked, the free edge
  // as it was; written again the same.
  Selection first{spline(QString())};
  Selection second{freeEdge};
  CHECK(relinkPicks(first, saved));
  CHECK(!relinkPicks(second, saved));
  CHECK(first.value(0).occurrence == QStringLiteral("O1"));
  CHECK(second.value(0).occurrence.isEmpty());
  QJsonObject again;
  addPickLinks(first, QStringLiteral("C2"), QStringLiteral("O2"), componentOf, again);
  addPickLinks(second, QStringLiteral("C2"), QStringLiteral("O2"), componentOf, again);
  CHECK(again == saved);

  // A surface sweep in the root along the spline whose auxiliary curve is
  // the skeleton's 3D sketch's line c5, both linked.
  const QJsonObject frame{{QStringLiteral("type"), QStringLiteral("auxiliary")},
                          {QStringLiteral("curve"), QJsonObject{{QStringLiteral("spatial_sketch"), QStringLiteral("F8")},
                                                                {QStringLiteral("curves"),
                                                                 QJsonArray{QStringLiteral("c5")}}}}};
  const QJsonObject sweepLinks{{QStringLiteral("F12"), link(QStringLiteral("O1"))},
                               {QStringLiteral("F8"), link(QStringLiteral("O1"))}};
  Selection path{spline(QString())};
  relinkPicks(path, sweepLinks);
  QJsonObject written;
  addPickLinks(path, QStringLiteral("C0"), QString(), componentOf, written);
  CHECK(keptFrame(frame, true, sweepLinks, written) == frame);
  CHECK(written == sweepLinks);
  // Turned parallel: the frame goes, and its curve's link with it.
  QJsonObject parallel;
  addPickLinks(path, QStringLiteral("C0"), QString(), componentOf, parallel);
  CHECK(keptFrame(frame, false, sweepLinks, parallel).isEmpty());
  CHECK(parallel == (QJsonObject{{QStringLiteral("F12"), link(QStringLiteral("O1"))}}));
  // No frame saved: none written, no link added.
  QJsonObject none;
  CHECK(keptFrame(QJsonObject(), true, sweepLinks, none).isEmpty());
  CHECK(none.isEmpty());
}

} // namespace

int pathLinksEditTests() {
  failures = 0;
  keyTests();
  pickTests();
  editTests();
  frameTests();
  surfaceTests();
  return failures;
}
MITCAD_UNIT_TEST(pathLinksEditTests);
