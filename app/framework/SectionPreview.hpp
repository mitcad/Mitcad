// SPDX-License-Identifier: MIT
#pragma once

// Section Analysis and Hide Above Sketch over a feature preview
// (mitcad#943). The view shows the bodies cut at a plane: the window clips
// the bodies at the marker (MainWindow::displayBodies, the model's
// analysis_clips), and a command's preview, which draws the bodies it
// changes, moves or makes with their new shapes, has those clipped by the
// same clip (the clips request's `preview` and `transform`, reference/construction-measure.md),
// off the UI thread as the section's rounds (framework/SectionWorker.hpp).
// Until a preview's clips are ready, each body it clips shows the last clip
// of a preview drawn for it, or the clip the view had before the command:
// never the uncut body. The caps are the faces the clip made in the plane,
// for the committed bodies and a preview's alike.

#include <memory>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonObject>
#include <QJsonValue>
#include <QSet>
#include <QString>

#include <Bnd_Box.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

namespace geometry {
class Shape;
} // namespace geometry

// A body as the view draws it at a cut: what it draws, the shape the clip
// cut (null for a body not cut) and whether the plane cut it (drawn behind
// the caps, BodyDisplay::sectioned).
struct SectionedShape {
  std::shared_ptr<geometry::Shape> shape;
  std::shared_ptr<geometry::Shape> uncut;
  bool sectioned = false;
};

// A body of a preview to clip: by its key (previewBodyKey), the model's
// preview of the body (`preview`; else the body at the marker, which the
// preview only places anew) and where the view places it.
struct PreviewClipTarget {
  QString key;
  std::string uid;
  bool preview = true;
  TopLoc_Location placement;
};

// The clips of a preview's bodies at a plane, by previewBodyKey; shared by
// the preview, its cached copies and the round that fills it.
struct PreviewSection {
  // The plane (design coordinates, as the window's cut plane).
  QJsonValue plane;
  // The bodies clipped.
  QSet<QString> keys;
  // Set once the round is done (on the UI thread).
  bool ready = false;
  // Once ready: what is left of each body, the clipped shape itself when
  // the plane leaves it whole (an empty shape: nothing left); null when
  // its clip failed, the body then drawn whole (logged as "Section: <uid>
  // shown whole: <error>", mitcad#392).
  QHash<QString, std::shared_ptr<geometry::Shape>> left;
  // The shape each clip cut: the model's preview of the body, or the body
  // at the marker.
  QHash<QString, std::shared_ptr<geometry::Shape>> uncut;
  // What each body shows until the clips are ready; one without an entry
  // (a body the preview makes, first drawn) shows nothing meanwhile.
  QHash<QString, SectionedShape> meanwhile;
};

// A body's key in a preview's clips: its uid and occurrence.
QString previewBodyKey(const std::string& uid, const std::string& occurrence);

// A body of a clips request (analysis_clips, prepare_clips): the model's
// preview of it (`preview`) or the body at the marker, placed in the
// design by `placement` (a rigid placement; the identity in the design's
// own coordinates).
QJsonObject previewClipTarget(const QString& uid, bool preview, const TopLoc_Location& placement);

// What a body draws of its clip `left` (PreviewSection::left) of `uncut`,
// `drawn` being what it draws whole (a stand-in of the interactive tier,
// or the body): `drawn` when the clip failed (null) or left it whole (the
// shape itself), else the clip, cut.
SectionedShape sectionedShape(const std::shared_ptr<geometry::Shape>& drawn,
                              const std::shared_ptr<geometry::Shape>& uncut,
                              const std::shared_ptr<geometry::Shape>& left);

// The plane of a cut ({"origin": [x, y, z], "normal": [x, y, z]} in design
// coordinates); false for none or a zero normal.
bool cutPlaneOf(const QJsonValue& plane, gp_Pnt& origin, gp_Dir& normal);

// The caps of a body cut at the plane through `origin` with the normal
// (design coordinates): the faces of its clip `cut` in the plane, in the
// body's coordinates, without those its `uncut` shape has there too (a
// sketch on the body's face; a null `uncut`: none). `placement` puts the
// body in the design. Faces without a surface (a mesh body's triangles)
// are none.
std::vector<TopoDS_Face> sectionCapFaces(const TopoDS_Shape& cut, const TopoDS_Shape& uncut,
                                         const TopLoc_Location& placement, const gp_Pnt& origin,
                                         const gp_Dir& normal);

// The faces' area together (mm²).
double facesArea(const std::vector<TopoDS_Face>& faces);

// A body's caps worked out with its clip on the section worker's thread
// (mitcad#3086) and kept with the clip, so that the view's update after a
// round, and any later drawing of the section at that plane (a body shown
// or hidden, the visual style), reads them instead of working them out on
// the UI thread: the faces (sectionCapFaces, in the body's coordinates),
// their area (facesArea) and their hatch in design coordinates at 45
// degrees and at 135 (sectionHatch of the body's caps at the section's
// one spacing, mitcad#5023), for the placement and the spacing they were
// worked out at (a body the view places elsewhere, as an explode view
// does, has its caps worked out as it is drawn; caps of another spacing
// are hatched again as they are drawn).
struct SectionCaps {
  TopLoc_Location placement;
  std::vector<TopoDS_Face> faces;
  double area = 0.0;
  TopoDS_Shape hatch;
  TopoDS_Shape mirroredHatch;
  double spacing = 0.0; // the hatch's (mm), as sectionCapsOf was given it
};

// The caps of a body's clip `cut` of `uncut` (as sectionCapFaces takes
// them, `placement` putting the body in the design) at the plane `axes`
// (design coordinates; the hatch runs along its axes), hatched `spacing`
// mm apart (sectionHatchSpacing of the bodies shown, the same for every
// body of the section). Never null.
std::shared_ptr<const SectionCaps> sectionCapsOf(const TopoDS_Shape& cut, const TopoDS_Shape& uncut,
                                                 const TopLoc_Location& placement, const gp_Ax3& axes,
                                                 double spacing);

// A copy of `caps` hatched again at `spacing` (mitcad#5023): a round's
// caps once the section's spacing has changed (the bodies shown changed),
// on the UI thread as they are drawn, once (the copy is kept with the
// clip). The faces, area and placement stay.
std::shared_ptr<const SectionCaps> rehatchedCaps(const SectionCaps& caps, const gp_Ax3& axes, double spacing);

// Whether hatches `a` and `b` mm apart are the same spacing (rounding
// aside): caps hatched at the one are not shown beside caps at the other.
bool sameHatchSpacing(double a, double b);

// The boxes of the bodies shown, for the one hatch spacing of a section's
// caps (mitcad#5023, sectionHatchSpacing): each body by the shape it has
// whole (before the cut), at its placement, so that the spacing does not
// change as the plane moves. A shape's box is measured once (by its
// triangulation where it has one) and kept while the shape lives, so a
// redraw of the section measures only the shapes new to it, and a body's
// box never changes because the view meshed it since. For the UI thread
// alone (the window's section rounds and its caps).
class SectionHatchBoxes {
public:
  // The spacing of a section's hatch over these bodies (shape and
  // placement each; null shapes are left out); 0 without any.
  double spacing(const std::vector<std::pair<std::shared_ptr<geometry::Shape>, TopLoc_Location>>& bodies);

private:
  struct Kept {
    std::weak_ptr<geometry::Shape> shape;
    Bnd_Box box;
  };
  std::unordered_map<const geometry::Shape*, Kept> m_boxes;
};

// MITCAD_TEST_SECTION_CLIP_FAIL=<uid>[,<uid>...] (mitcad#1230): for UI
// tests, the clips that cut these bodies fail, wherever a section clips
// them (the view's rounds, the clips on the UI thread, a feature
// preview's), as a clip OCCT cannot make would: the body is drawn whole
// and the window reports it. A plane that keeps or removes such a body
// whole cuts nothing and fails nothing. The error of a body named there
// whose clip `clipped` of `source` cut it; empty otherwise and without the
// variable.
QString testClipFailure(const QString& uid, const std::shared_ptr<geometry::Shape>& clipped,
                        const std::shared_ptr<geometry::Shape>& source);

// The new shapes a section round meshed for the view (mitcad#4530; the
// clips of Section Analysis' and a feature preview's rounds) marked as
// meshed to the end for display (geometry::Shape::set_display_meshed), as
// a job marks the bodies it meshed (framework/DisplayMeshes): the view's
// drawers then draw them from those meshes and never run OCCT's mesher
// over them on the UI thread (view/ViewTessellation.hpp's drawerMeshes and
// viewMeshes). Unmarked, every new clip was meshed again there as each
// frame was drawn, and a face the round's meshing failed on or gave up on
// was tried again there without a time limit, which on a large assembly
// left the window without a response while its memory grew. `complete`:
// the meshing ran to its end (not stopped, not thrown): every shape is
// marked, a face left without a triangulation then not drawn; otherwise
// only the shapes whose faces all have a triangulation. Null shapes are
// skipped.
void markMeshedForView(const std::vector<std::shared_ptr<geometry::Shape>>& shapes, bool complete);

// Logs how a body's clip was made when it took more than the plain cut
// (mitcad#1230; the clip's geometry::Shape::infos): "Section: F2.b0
// clipped at attempt 2, with a fuzzy value of 1e-06 mm (plain cut: the
// boolean failed)". Nothing for a null clip or one made at once.
void logClipAttempts(const QString& uid, const std::shared_ptr<geometry::Shape>& clipped);

} // namespace mitcad
