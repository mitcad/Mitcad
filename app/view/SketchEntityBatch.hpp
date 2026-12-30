// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <AIS_Shape.hxx>
#include <Bnd_Box.hxx>
#include <Graphic3d_ArrayOfPrimitives.hxx>
#include <Graphic3d_Aspects.hxx>
#include <Graphic3d_DisplayPriority.hxx>
#include <Graphic3d_Structure.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

class SketchEntityBatch;
class SketchEntityBatches;

// A shown sketch entity in the view, or its copy through the bodies, drawn
// with the other entities of its layer in a few batch objects
// (SketchEntityBatches, mitcad#5257) rather than as an object of its own:
// a dense drawing's 50192 entities and their copies were as many objects,
// each with its own buffers, drawn one by one at every frame and every
// hover (their layers are immediate), and made one by one on the window's
// thread.
//
// The entity itself stays an AIS_Shape in the context, displayed and
// pickable as before: its picks, its hover (OCCT's dynamic highlight), its
// style (its drawer, which the view's style functions set) and its logs
// are its own. It is displayed in kBatchedMode, which draws nothing and,
// after displayWithoutPresentation(), makes no presentation either, and
// highlighted in AIS_WireFrame (its hilight mode), whose presentation is
// what it always drew, computed when the pointer first comes over it. Its
// display and redraw(), called after every change of its style or its
// dashes, tell its batches, which take what its wireframe would draw
// (drawnSegments, drawnPoints) at their next update, for all the members
// that changed at once on all cores (prepare()), and draw it from that.
//
// A copy through the bodies is never displayed in the context: it is not
// picked; redraw() tells its batches after each change.
class SketchEntityShape : public AIS_Shape {
public:
  // The display mode that draws nothing (AIS_Shape's own are 0 to 2).
  static constexpr int kBatchedMode = 3;

  explicit SketchEntityShape(const TopoDS_Shape& shape);

  bool AcceptDisplayMode(const int mode) const override {
    return mode == kBatchedMode || AIS_Shape::AcceptDisplayMode(mode);
  }

  using AIS_Shape::BoundingBox;
  // Its box in kBatchedMode: its shape's, where its wireframe lies. OCCT
  // takes an object's box from its displayed presentation, and the picks'
  // search tree skips an object whose box is void: the batched
  // presentation, which draws nothing, left every entity unpickable, and
  // a click went to the profile under the curve.
  void BoundingBox(Bnd_Box& box) override;

  // Its first display, in kBatchedMode, makes no presentation
  // (mitcad#5495): a dense drawing's 50192 entities each had an empty one,
  // with its structure in the graphic driver, made one by one on the
  // window's thread and gone through in their layers at every frame. OCCT
  // displays an object without presentations of its own (its
  // HasOwnPresentations) by calling Compute without one; Compute takes the
  // setting back there, so that the display then loads and activates its
  // picks, and its highlights make their wireframe, as any object's. A
  // Redisplay finds no presentation to compute again and so tells the
  // batches nothing: redraw() after it.
  void displayWithoutPresentation() { myHasOwnPresentations = false; }

  // Drawn with the very style `styled` was given: its color, its width and
  // its aspects themselves, not copies of them (mitcad#6489). A style is
  // some 12 aspects of over half a kilobyte each, and a dense drawing's
  // 77 813 entities and copies, nearly all drawn alike, each had their own.
  // The dashes are each line's own (SketchDashLines::setDash). Writes both
  // objects: one thread at a time for the objects that share a style while
  // they are given it.
  void shareStyle(const occ::handle<SketchEntityShape>& styled);
  // Whether its aspects may be another's too. A change of its style
  // (SetColor and SetWidth, where every one of the view's begins) first
  // gives it copies of its own, so that it changes no other's.
  bool sharesStyle() const { return m_sharesStyle; }
  void SetColor(const Quantity_Color& color) override;
  void SetWidth(const double width) override;

  // The batches that draw it (null: none), from SketchEntityBatches::add
  // to its remove.
  SketchEntityBatches* batches() const { return m_batches; }

  // What it draws changed (its style, its dashes, its shape): taken again
  // by prepare() at its batches' next update, which it tells.
  void redraw();

  // Whether what it draws changed since prepare() took it last.
  bool stale() const { return m_stale; }

  // Takes what its wireframe presentation draws now, with its drawer's
  // style. Reads only this object, its shape and its drawer (and the
  // drawer's link): the batches run it for many members at once on all
  // cores, the window's thread waiting.
  void prepare();

  // What its wireframe draws, as prepare() last took it: the lines'
  // segments (their end points in pairs, in the design) and the free
  // points (a sketch point's marker).
  const std::vector<gp_Pnt>& drawnSegments() const { return m_segments; }
  const std::vector<gp_Pnt>& drawnPoints() const { return m_points; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;

  // The segments its wireframe presentation draws: its edges' polylines
  // (SketchDashLines: the pieces of its pattern).
  virtual void computeSegments(std::vector<gp_Pnt>& segments);

private:
  friend class SketchEntityBatches;
  void ownStyle();

  // Where it is drawn, kept here by its batches (mitcad#6489: in a map by
  // object before, a node and several lookups per member): its batch, that
  // batch's bin, and the update() that last found it in the batch's list.
  SketchEntityBatches* m_batches = nullptr;
  SketchEntityBatch* m_batch = nullptr;
  std::pair<int, int> m_bin;
  std::size_t m_listed = 0;
  bool m_sharesStyle = false;
  bool m_stale = true;
  std::vector<gp_Pnt> m_segments;
  std::vector<gp_Pnt> m_points;
};

// A whole sketch's highlight: the shown sketch's own curves and points as
// one object, with one owner for all its picks. AIS_Shape made its lines and
// picks one entity after the other on the window's thread (mitcad#6489: a
// quarter of a second for a dense drawing's 50 192, at the click on its row
// before sketch mode). Here each entity's are made by OCCT's own calls on
// all cores and added in the order AIS_Shape adds them: the points, then the
// curves. Anything but loose points and curves with their polylines (a
// text's outline), or another display mode, is AIS_Shape's.
class WholeSketchShape : public AIS_Shape {
public:
  explicit WholeSketchShape(const TopoDS_Shape& shape);

  // Whether the shape is a compound of points and curves alone, each curve
  // with its polyline (giveViewEdgePolygons).
  bool loose() const { return m_loose; }

  // What its wireframe draws: the curves' segments (their end points in
  // pairs) and the points. False when they could not be made.
  bool drawn(std::vector<gp_Pnt>& segments, std::vector<gp_Pnt>& points) const;

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override;

private:
  bool m_loose = false;
  std::vector<TopoDS_Shape> m_parts; // the points, then the curves
  std::size_t m_pointCount = 0;      // how many of them are points
};

// One batch object (SketchEntityBatches): its members' segments and points
// drawn in one group per line look (color with its opacity, width, line
// type, blending) and per marker look (image, type, scale, color), in the
// members' order. Not pickable: its members are.
class SketchEntityBatch : public AIS_InteractiveObject {
public:
  SketchEntityBatch() = default;

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

  // Its members, each a SketchEntityShape whose batches() are the ones
  // this batch belongs to; a member taken away or erased is not drawn.
  std::vector<occ::handle<SketchEntityShape>> members;
  bool dirty = true;
  // A member of the list was taken away or moved to another batch since the
  // last update: the list is gone through for it then.
  bool thinned = false;

  // Its groups' looks and arrays made from its members now, for its next
  // presentation (mitcad#5392). Reads only its members, their drawers and
  // what they took (prepare()), and writes only this batch: the batches
  // run it for all the changed batches at once on all cores, before the
  // context computes their presentations one by one on the window's
  // thread, which then only take the groups made. A presentation computed
  // without it makes them itself, as before.
  void build();
  // The groups build() made and no presentation took, let go.
  void forgetBuilt() {
    m_built.clear();
    m_hasBuilt = false;
  }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override;

private:
  // One group of the presentation: its look (a line or marker aspect) and
  // its primitives.
  struct Group {
    occ::handle<Graphic3d_Aspects> aspect;
    occ::handle<Graphic3d_ArrayOfPrimitives> array;
  };
  std::vector<Group> groups() const;
  std::vector<Group> m_built;
  bool m_hasBuilt = false;
};

// The batch objects that draw the shown sketch entities and their copies
// through the bodies (mitcad#5257): per layer and display priority, chunks
// of at most kChunkSize members, each a SketchEntityBatch. A change of a
// member computes only its chunk again.
class SketchEntityBatches {
public:
  // Members per batch object: a change of one entity (a drag's step)
  // computes this many again, not the whole drawing.
  static constexpr std::size_t kChunkSize = 2048;

  explicit SketchEntityBatches(const occ::handle<AIS_InteractiveContext>& context);
  ~SketchEntityBatches();
  SketchEntityBatches(const SketchEntityBatches&) = delete;
  SketchEntityBatches& operator=(const SketchEntityBatches&) = delete;

  // Drawn from now on by a batch of the layer and priority (once; another
  // add of the same member moves it). The member's own presentation draws
  // nothing (an entity displayed in kBatchedMode, a copy not displayed).
  void add(const occ::handle<SketchEntityShape>& member, Graphic3d_ZLayerId layer,
           Graphic3d_DisplayPriority priority = Graphic3d_DisplayPriority_Normal);
  // No longer drawn; its batch computed again. Objects these batches do not
  // draw are ignored.
  void remove(AIS_InteractiveObject* member);
  // Its look or shape changed: its batch is computed again at the next
  // update(). Objects these batches do not draw are ignored.
  void changed(AIS_InteractiveObject* member);
  // Computes the batches whose members changed (before a frame or a fit),
  // the changed members' lines and points taken first on all cores; true
  // when any was.
  bool update();
  // The boxes of the members drawn (each its shape's), added to `boxes`,
  // and the batches' own structures, which may span sketches far apart, to
  // `structures` (mitcad#7093).
  void memberBoxes(std::vector<Bnd_Box>& boxes, std::unordered_set<const Graphic3d_Structure*>& structures) const;
  // Takes every batch object off the view, or shows it again as it was
  // drawn: a dense sketch set aside (mitcad#6402). Nothing is computed.
  void setShown(bool shown);
  // Takes every batch object out of the context and forgets every member.
  void removeAll();
  // Forgets every member and batch without telling the context (it is
  // being taken down with everything in it).
  void release();

  // The batch objects themselves, for how they meet the bodies in the view
  // (mitcad#7107).
  std::vector<occ::handle<AIS_InteractiveObject>> drawnObjects() const;

  // For the log: the batch objects shown and the members they draw.
  std::size_t objects() const;
  std::size_t members() const { return m_members; }
  // For the timing log: the members whose drawing the last update()
  // took again, and the batches it computed.
  std::size_t lastPrepared() const { return m_lastPrepared; }
  std::size_t lastComputed() const { return m_lastComputed; }

private:
  struct Bin {
    Graphic3d_ZLayerId layer = Graphic3d_ZLayerId_Default;
    Graphic3d_DisplayPriority priority = Graphic3d_DisplayPriority_Normal;
    std::vector<occ::handle<SketchEntityBatch>> chunks;
  };

  // `member` as one these batches draw, else null.
  SketchEntityShape* drawnHere(AIS_InteractiveObject* member) const;
  // The members drawn here told that they no longer are: they may outlive
  // the batches (the view's lists).
  void letGo();

  occ::handle<AIS_InteractiveContext> m_context;
  // Keyed by layer and priority. A batch's list holds each of its members,
  // and until the next update those taken away from it.
  std::map<std::pair<int, int>, Bin> m_bins;
  std::size_t m_members = 0;
  std::size_t m_updates = 0;
  bool m_dirty = false;
  std::size_t m_lastPrepared = 0;
  std::size_t m_lastComputed = 0;
};

} // namespace mitcad
