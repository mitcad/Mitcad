// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <map>
#include <unordered_map>
#include <utility>
#include <vector>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <AIS_Shape.hxx>
#include <Bnd_Box.hxx>
#include <Graphic3d_ArrayOfPrimitives.hxx>
#include <Graphic3d_Aspects.hxx>
#include <Graphic3d_DisplayPriority.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <SelectMgr_Selection.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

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

  // The batches that draw it, set by SketchEntityBatches::add (null: none).
  SketchEntityBatches* batches() const { return m_batches; }
  void setBatches(SketchEntityBatches* batches) { m_batches = batches; }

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
  SketchEntityBatches* m_batches = nullptr;
  bool m_stale = true;
  std::vector<gp_Pnt> m_segments;
  std::vector<gp_Pnt> m_points;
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
  // Room for `more` members to come (mitcad#5910): a dense drawing's
  // entities and copies (77 813) added one by one grew the members' map
  // step by step, each step placing every member again.
  void reserve(std::size_t more) { m_where.reserve(m_where.size() + more); }
  // No longer drawn; its batch computed again. Unknown objects are ignored.
  void remove(const AIS_InteractiveObject* member);
  // Its look or shape changed: its batch is computed again at the next
  // update(). Unknown objects are ignored.
  void changed(const AIS_InteractiveObject* member);
  // Computes the batches whose members changed (before a frame or a fit),
  // the changed members' lines and points taken first on all cores; true
  // when any was.
  bool update();
  // Forgets every member and batch without telling the context (it is
  // being taken down with everything in it).
  void release();

  // For the log: the batch objects shown and the members they draw.
  std::size_t objects() const;
  std::size_t members() const { return m_where.size(); }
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

  occ::handle<AIS_InteractiveContext> m_context;
  // Keyed by layer and priority.
  std::map<std::pair<int, int>, Bin> m_bins;
  // Each member's batch and bin; `listed` is the update() that last found
  // it in its batch's list, so that one listed twice is kept once
  // (mitcad#5392: a set per batch before, its node per member).
  struct Place {
    SketchEntityBatch* batch = nullptr;
    std::pair<int, int> bin;
    SketchEntityShape* member = nullptr;
    std::size_t listed = 0;
  };
  // Looked up for each member of each changed batch (some 78 000 at a
  // dense drawing's open): hashed (mitcad#5392); nothing reads it in order.
  std::unordered_map<const AIS_InteractiveObject*, Place> m_where;
  std::size_t m_updates = 0;
  bool m_dirty = false;
  std::size_t m_lastPrepared = 0;
  std::size_t m_lastComputed = 0;
};

} // namespace mitcad
