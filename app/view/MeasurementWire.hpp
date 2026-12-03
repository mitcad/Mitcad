// SPDX-License-Identifier: MIT
#pragma once

// Measure's wire over the view (mitcad#1979, mitcad#2989): the dimension
// line between the measured points with its end marks, the dashed guides
// beside it, and what the log says of them. Plain OCCT and Qt Core,
// without the view: InspectCommands builds the wire, OcctViewer::setPreview
// and setPreviewGuide draw and log it, the unit test
// tests/measurement_wire.cpp checks it.
//
// The wire is an optional overlay: a part of it OCCT cannot draw or read
// (an edge without a 3D curve or a curve on a surface, an infinite range,
// a point off every finite coordinate) is left out of it, never thrown
// out of the viewer, so that the measured values stay in the panel and
// Measure takes new picks or closes (mitcad#2989).

#include <QString>

#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

// Whether `p` has three finite coordinates.
bool finitePoint(const gp_Pnt& p);

// The straight edge from `p` to `q`, or a null edge where the two are
// closer than OCCT's confusion distance (a zero length: no line to draw),
// either is not finite, or OCCT cannot make the edge.
TopoDS_Edge measurementSegment(const gp_Pnt& p, const gp_Pnt& q);

// The main distance as a dimension line (mitcad#1979): the line between
// its points and each end as a vertex of its own, which the measurement
// wire draws as a ball (its end marks). Points that coincide (a zero
// distance, closer than OCCT's confusion distance) get one mark and no
// line; where a point is not finite, the other gets the one mark.
void addMeasurementDimension(BRep_Builder& builder, TopoDS_Compound& drawn, const gp_Pnt& p, const gp_Pnt& q);

// Whether the view can draw `edge` and the log read its ends: not
// degenerated, with a 3D curve or a curve on a surface, a finite range and
// finite end points.
bool usableWireEdge(const TopoDS_Edge& edge);

// `shape` with only what can be drawn and read (mitcad#2989): its usable
// edges (usableWireEdge) and its vertices on no edge with finite points;
// `leftOut` counts the edges and vertices left out. `shape` itself when
// nothing is left out; a null shape when nothing is left.
TopoDS_Shape usableMeasurementWire(const TopoDS_Shape& shape, int& leftOut);

// A wire's straight edges with their ends ("from x,y,z to x,y,z"), its
// other edges counted, and in `marks` its vertices on no edge (a
// measurement's end marks), for the logs of Measure's guides
// (mitcad#1979). Edges it cannot read are counted as "unusable edges",
// never thrown.
QString measurementWireLines(const TopoDS_Shape& shape, int& marks);

} // namespace mitcad
