// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <memory>
#include <type_traits>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <AIS_DisplayMode.hxx>
#include <AIS_Shape.hxx>
#include <Poly_Polygon3D.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_LineAspect.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <SelectMgr_Selection.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_TShape.hxx>

namespace mitcad::geometry {
class Shape;
} // namespace mitcad::geometry

namespace mitcad {

// The view's lines (mitcad#1633): a body's edges, in every visual style,
// the edges and face boundaries of its highlights, of the hover and of the
// hover chain, sketch curves, projected curves and the profiles' outlines
// are all drawn from polylines made with these parameters, whatever the
// size of the shape they belong to: a chordal error of kViewEdgeDeviation
// and at most kViewEdgeAngle a step (a circle in at least 90 pieces a
// turn, a large one finer by the deviation). The same curve so gives the
// same polyline wherever it is drawn, and two curves that lie on each
// other (a projected curve on the body's edge) part by less than twice
// the deviation, under a pixel up to about 1 000 pixels a millimetre. An
// edge whose polyline would take more than kViewEdgeMaxPoints points (a
// circle of metres) is cut with a deviation four times as large, as often
// as that takes.
//
// Before, the lines were the edges' polygons on the faces' display meshes
// (a body's deviation by its size, up to 0.5 mm, mitcad#1275, and small
// circles in as few as 12 pieces a turn, mitcad#879), or polygons the
// presentations meshed on the UI thread with a deviation by the size of
// the shape drawn: at a deep zoom the round edges were polylines, and a
// highlight or a projected curve ran beside the line under it. Faces keep
// their display meshes (edges are cheap, faces are not).
//
// The model's shapes are never written here (mitcad#1553): a body's edges
// are drawn from detached copies (ViewEdges), new edges on the same curves
// that carry the polylines; only the view's own shapes (sketch entities,
// built from the sketch query's numbers, mitcad#1586) get their polylines
// in place (giveViewEdgePolygons).
constexpr double kViewEdgeDeviation = 0.001;
constexpr double kViewEdgeAngle = 4.0 * 3.14159265358979323846 / 180.0;
constexpr int kViewEdgeMaxPoints = 20000;

// An edge's polyline with the view's line parameters, in the coordinates
// of the edge as it is located; null when the edge has no curve
// (degenerated, or a mesh's edge).
occ::handle<Poly_Polygon3D> viewEdgePolygon(const TopoDS_Edge& edge);

// Gives every edge of a shape of the view's own its polyline as its 3D
// polygon (only for shapes no model thread reads: sketch entities).
void giveViewEdgePolygons(const TopoDS_Shape& own);
// The same for many shapes at once, on all cores (mitcad#5257: the 22571
// curves of a dense drawing): each edge once, however many of the shapes
// share it, each task writing its own edge only.
void giveViewEdgePolygons(const std::vector<TopoDS_Shape>& own);

// An edge of a shape, where the shape has it, and what is drawn in its
// place, in the shape's coordinates (mitcad#7648): the copies a body cut by a
// section draws of the edge's pieces. A piece's polyline begins at the cut,
// so its points lie elsewhere on the curve than the whole edge's, and a
// highlight drawn with those lay in places a little behind the body's own
// line, which showed through its middle.
struct ViewEdgePieces {
  TopoDS_Shape edge;
  std::vector<TopoDS_Shape> drawn;
};

// Detached copies of a shape's edges for drawing (mitcad#1633): each edge
// with a curve as a new edge on the same curve and range with its
// polyline (viewEdgePolygon) as its 3D polygon and nothing else, so that
// drawing it reads no record of the model's edge and meshes nothing; an
// edge without a curve (a mesh body's) drawn as it is, from the meshes it
// has. Copies are taken from `caches` where one already has the edge (a
// shown body's, so that a highlight of its edge lies on the polyline the
// body is drawn with), else made, in parallel. Built when a body is shown,
// dropped with it (OcctViewer::BodyEntry::edges).
//
// Smooth seams (mitcad#1773, mitcad/geometry/smooth_seams.hpp) are left
// out of what is drawn: an edge with one surface on both sides (a
// cylinder's or a sphere's seam, the edge between two pieces of one face
// that a split left; with `named`, the Shape whose occt() `shape` is, by
// their names too, unless the pieces lie on provably different analytic
// surfaces, mitcad#2148) across which the surface runs on smoothly. They keep
// their copies (a highlight of such an edge, selected through the model,
// is drawn), but are not drawn with the shape in any visual style, and its
// FineEdges objects do not pick them (dropSmoothSeams). A cache whose
// source is the same shape gives its seams, so a highlight of the whole
// body leaves out what the body leaves out.
class ViewEdges {
public:
  explicit ViewEdges(const TopoDS_Shape& shape, const std::vector<const ViewEdges*>& caches = {},
                     const geometry::Shape* named = nullptr, const std::vector<ViewEdgePieces>& pieces = {});

  // The shape the copies are of.
  const TopoDS_Shape& source() const { return m_source; }
  // What is drawn for it: a compound of the copies, each where and as the
  // source has its edge, but its smooth seams, and the source's free
  // vertices.
  const TopoDS_Shape& drawn() const { return m_drawn; }
  // The copy of the source's edge (any of its places), unlocated; null when
  // the source has no such edge or it is drawn as it is.
  TopoDS_Edge copyOf(const TopoDS_Shape& edge) const;
  // How many of the source's edges have a copy, and how many of those were
  // made here, not taken from the caches (mitcad#5492).
  std::size_t size() const { return m_copies.size(); }
  std::size_t made() const { return m_made; }
  // How many of the source's edges are drawn, and how many are left out as
  // smooth seams (mitcad#1773).
  std::size_t drawnCount() const { return m_drawnCount; }
  std::size_t seamCount() const { return m_seams.size(); }
  // Whether the source's edge (any of its places) is a smooth seam, left
  // out of what is drawn and picked.
  bool smoothSeam(const TopoDS_Shape& edge) const;
  // For UI tests: of this shape's edges, how many `body` has too, and how
  // many of those are drawn with `body`'s own copy.
  std::pair<std::size_t, std::size_t> sharedWith(const ViewEdges& body) const;
  // Every copy, by the source edge's TShape.
  const std::unordered_map<const TopoDS_TShape*, TopoDS_Edge>& copies() const { return m_copies; }

  // A body's copies shared with the bodies' copies made before it
  // (mitcad#5609), from any thread. A model's operation works on a copy of
  // its input's topology that keeps the input's curves (InputCopy,
  // geometry/src/history.hpp), so the body of each state (rolled back, a
  // preview, the one at the end) has edges of their own on the curves of
  // the state before: found by their data (as `caches` are) they matched
  // none (a dense design's body: 1629 made, none taken, 1 s on the window's
  // thread each time it was drawn anew). An edge's copy is a new edge on its
  // curve and range only, so the copies are found by those: the copy of an
  // edge on the same curve object, in the same frame and range, that a body
  // still kept has is taken. Like the constructor's otherwise; offers its
  // own copies to the bodies made after it while it is kept.
  static std::shared_ptr<const ViewEdges> forBody(const TopoDS_Shape& shape,
                                                  const std::vector<const ViewEdges*>& caches = {},
                                                  const geometry::Shape* named = nullptr);
  // A body's copies made in the model's job that meshed it for display
  // (mitcad#5609: off the window's thread), after its meshing: forBody's,
  // kept until the view takes them (takeForBody) or until kPreparedBodies
  // later ones push them out. None for a shape whose copies forBody has
  // made and someone keeps.
  static std::shared_ptr<const ViewEdges> prepareForBody(const TopoDS_Shape& shape, const geometry::Shape* named);
  // The copies forBody made for `shape` itself (IsSame) that someone still
  // keeps, a prepared one too, which is then no longer kept for the view;
  // null when there are none.
  static std::shared_ptr<const ViewEdges> takeForBody(const TopoDS_Shape& shape);
  // Whether forBody made copies for `shape` itself that someone keeps.
  static bool madeForBody(const TopoDS_Shape& shape);
  static constexpr std::size_t kPreparedBodies = 64;
  // How many of the copies forBody took from other bodies' copies by their
  // curves (counted in size(), not in made()).
  std::size_t fromBodies() const { return m_fromBodies; }
  // An edge's curve, frame and range, by which forBody finds copies
  // (ViewEdges.cpp).
  struct EdgeCurve;
  // How long its steps took, in milliseconds (mitcad#5649: a dense design's
  // body took 0.9 to 1 s with nearly all of its copies taken, so that the
  // log says where the time goes): its smooth seams, the walk over its
  // edges with the copies found in the caches and by their curves, the
  // copies made, and the compound drawn.
  struct Steps {
    double seams = 0.0;
    double walk = 0.0;
    double made = 0.0;
    double drawn = 0.0;
  };
  const Steps& steps() const { return m_steps; }

private:
  ViewEdges() = default;
  // The constructor's work; with `curves`, forBody's: copies taken by
  // their curves too, and each edge's curve given back for the index.
  void build(const TopoDS_Shape& shape, const std::vector<const ViewEdges*>& caches, const geometry::Shape* named,
             std::vector<EdgeCurve>* curves);

  TopoDS_Shape m_source;
  TopoDS_Shape m_drawn;
  std::unordered_map<const TopoDS_TShape*, TopoDS_Edge> m_copies;
  // The smooth seams, by the source edge's TShape.
  std::unordered_set<const TopoDS_TShape*> m_seams;
  std::size_t m_drawnCount = 0;
  std::size_t m_made = 0;
  std::size_t m_fromBodies = 0;
  Steps m_steps;
};

// Draws `drawn` (ViewEdges::drawn) into a presentation as lines, with the
// drawer's aspects, or `aspect` for every line when given (the face
// boundaries' look).
void drawViewEdges(const occ::handle<Prs3d_Presentation>& presentation, const TopoDS_Shape& drawn,
                   const occ::handle<Prs3d_Drawer>& drawer, const occ::handle<Prs3d_LineAspect>& aspect);

// Makes the hover and OCCT's own selection highlight of a face or an edge
// of the object draw its lines from the copies too: the selection's owners
// of decomposed faces and edges are replaced by owners whose highlight
// presentation is FineLines of their shape, with `edges`' copies (the face
// itself from its display mesh). Picking is unchanged: the owners keep the
// model's face or edge as their shape.
void drawOwnersFrom(const occ::handle<SelectMgr_Selection>& selection, const std::shared_ptr<const ViewEdges>& edges);

// A presentable shape (AIS_Shape, AIS_ColoredShape, the highlight's
// StdSelect_Shape) whose lines are drawn from detached copies
// (mitcad#1633): in the wireframe mode its edges and free vertices, in the
// shaded mode its faces from their display meshes and, when the drawer
// asks for face boundaries, the boundaries from the copies in the face
// boundary aspect. Its shape stays the model's.
template <class Base>
class FineLines : public Base {
public:
  template <class... Args>
  explicit FineLines(std::shared_ptr<const ViewEdges> edges, Args&&... args)
      : Base(std::forward<Args>(args)...), m_edges(std::move(edges)) {}

  const std::shared_ptr<const ViewEdges>& viewEdges() const { return m_edges; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override {
    const occ::handle<Prs3d_Drawer> drawer = this->Attributes();
    if (!m_edges || drawer.IsNull() || (mode != AIS_WireFrame && mode != AIS_Shaded)) {
      Base::Compute(manager, presentation, mode);
      return;
    }
    const bool faces = TopExp_Explorer(m_edges->source(), TopAbs_FACE).More();
    if (mode == AIS_WireFrame || !faces) {
      drawViewEdges(presentation, m_edges->drawn(), drawer, occ::handle<Prs3d_LineAspect>());
      return;
    }
    if (!drawer->FaceBoundaryDraw()) {
      Base::Compute(manager, presentation, mode);
      return;
    }
    // The faces without their boundaries from the meshes, then the
    // boundaries from the copies.
    drawer->SetFaceBoundaryDraw(false);
    Base::Compute(manager, presentation, mode);
    drawer->SetFaceBoundaryDraw(true);
    drawViewEdges(presentation, m_edges->drawn(), drawer, drawer->FaceBoundaryAspect());
  }

  std::shared_ptr<const ViewEdges> m_edges;
};

// Takes the smooth seams of `edges` (ViewEdges::smoothSeam) out of the
// selection: their decomposed edge owners' sensitive entities are dropped,
// so that no line is hovered or picked where none is drawn (mitcad#1773).
// The faces at them and the whole shape stay pickable there.
void dropSmoothSeams(const occ::handle<SelectMgr_Selection>& selection, const ViewEdges& edges);

// The picks of a large body's faces, edges or vertices (`mode`, one of
// AIS_Shape's) made on all cores (mitcad#6402): those AIS_Shape makes, by
// OCCT's own calls, in its order, with what dropSmoothSeams and
// drawOwnersFrom then change of them. A raise of a dense drawing's regions
// has 28 700 faces and 84 482 edges, whose picks took the window's thread
// nearly a second at the end of each edit. False, with nothing added, for any
// other mode, a body of fewer edges, one OCCT would mesh for its picks, or
// when a pick could not be made: AIS_Shape's then.
bool partPicksOnAllCores(const occ::handle<SelectMgr_Selection>& selection, const occ::handle<AIS_Shape>& object,
                         int mode, const std::shared_ptr<const ViewEdges>& edges);

// An interactive shape (AIS_Shape, AIS_ColoredShape) drawn as FineLines,
// whose faces' and edges' hover is drawn so too (drawOwnersFrom). Picking
// and selection stay the model's faces and edges, but for its smooth
// seams, which are not picked (dropSmoothSeams).
template <class Base>
class FineEdges : public FineLines<Base> {
public:
  using FineLines<Base>::FineLines;

protected:
  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override {
    if constexpr (std::is_same_v<Base, AIS_Shape>) {
      if (partPicksOnAllCores(selection, this, mode, this->m_edges)) {
        return;
      }
    }
    Base::ComputeSelection(selection, mode);
    if (this->m_edges) {
      dropSmoothSeams(selection, *this->m_edges);
      drawOwnersFrom(selection, this->m_edges);
    }
  }
};

} // namespace mitcad
