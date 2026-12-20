// SPDX-License-Identifier: MIT
#pragma once

// Modelled screw threads: the 60-degree profile (ISO metric, Unified) or
// the trapezoidal one (ISO 2901) of given diameters, of one start or
// several, built on cylindrical faces.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// Lengths in millimetres, angles in radians.
//
// The profile is the basic profile of ISO 68-1 (also Unified): flanks at 30
// degrees to the radial direction (`flank_angle`; 15 degrees for the
// trapezoidal profile of ISO 2901, mitcad#893), the thread exactly half a
// pitch wide at the pitch diameter, cut off by flat crests and roots at the
// major and minor diameters (no rounding; `rounding` rounds them, the
// Whitworth profile's, mitcad#4160). An external thread has its crests on the
// major diameter and its roots on the minor one, an internal thread the
// other way round. The basic diameters (D, D1 = D - 5H/4, D2 = D - 3H/4,
// H = 0.866025 P) give the basic profile; a tolerance class's diameters
// (each the middle of its tolerance) give the class's profile with the
// same flanks. Extra clearance (`radial_clearance`, `flank_clearance`)
// moves and thins that profile for a looser fit.
//
// Along the threaded part of a face the material becomes exactly the
// thread: what lies between the root and the face beyond the profile is
// removed, and where the face lies inside the crest (a shaft thinner than
// the major diameter, a bore wider than the minor one) the teeth are added
// up to the crest. The part runs between planes across the axis; at an end
// of the face with no material beyond it (the free end of a shaft, the
// mouth of a hole) the thread runs out through it. So it does, by a pitch,
// at an end of the face beyond which material lies only on the material's
// side of the crest (mitcad#1300): a cone or a countersink that opens away
// from a hole's thread, a shaft's end chamfer or a neck narrowing away
// from its thread; the grooves cut into that face as far as they reach
// it, and fade out of it. Material past the end on the crest's other side
// (a hole's floor or narrower continuation, a shaft's shoulder or wider
// continuation) stops the thread there. An end against the
// body that is uneven (a shank under a head's serrated underside; the
// face's end not one circle across the axis) ends the thread a hundredth
// of a pitch short of where the face ends all round (mitcad#901), so that
// it cuts nothing beyond the face. `flat_ends` keeps the ends as threads
// were cut before mitcad#1300.
//
// The helix: take the axis pointing up (+Z; axes across Z towards +Y, the
// X axis towards +X), whichever way the face's surface runs. From the
// face's end at the low end of that axis, at the reference direction (the
// world X axis projected onto the plane across the axis; the Y axis for
// axes within about 25 degrees of X) turned by `angle` about the axis
// (right-hand rule), an external thread's groove spans the first half
// pitch at the pitch diameter, an internal thread's tooth the same half
// pitch (so that a bolt and a nut threaded from the same plane mate).
//
// A thread of several `starts` (mitcad#893) has that many grooves, evenly
// spaced round the axis and a pitch apart along it, each on a helix of lead
// starts x pitch: the first groove is placed as above (rising a lead a
// turn), the others are it turned by 360 / starts degrees about the axis.
// In every section through the axis its profile is a single-start thread's
// of the same pitch.
struct ThreadSpec {
  std::string feature;
  // Cylindrical faces of the body (references; all pieces of each).
  std::vector<std::string> faces;
  // The axial distance from one tooth to the next.
  double pitch = 0.0;
  // The number of starts, 1 to 64 (mitcad#893): the helices' lead is
  // starts x pitch.
  int starts = 1;
  // The flanks' angle to the radial direction (half the profile's included
  // angle), more than 0 and at most 45 degrees: 30 degrees for the
  // 60-degree profile, 15 for the trapezoidal one (mitcad#893).
  double flank_angle = 0.52359877559829887308;
  // Diameters: the major one, the minor one and the pitch diameter.
  double major = 0.0;
  double minor = 0.0;
  double pitch_diameter = 0.0;
  bool right_handed = true;
  double angle = 0.0;
  // Per face (in the order of `faces`), the angle it is turned by instead
  // of `angle` (a pattern's copies, mitcad#733); empty: `angle` for all.
  std::vector<double> angles;
  // Over the whole face; otherwise `length` from `offset` measured from
  // the end the cylinder's axis points to (`high_end`) or from the other
  // end.
  bool full_length = true;
  double length = 0.0;
  double offset = 0.0;
  bool high_end = true;
  // Extra clearance (mitcad#195), both 0 or more. `radial_clearance` moves
  // the whole profile (crests, roots, flanks and the pitch diameter) along
  // the radius, outwards for an internal thread and inwards for an
  // external one: 0.2 changes each diameter by 0.4. Then
  // `flank_clearance` moves each flank by that distance perpendicular to
  // itself into the tooth (an external thread's tooth thinner, an internal
  // thread's groove wider): the flanks keep their angle and the pitch, and
  // the crests and roots their radii, so each flank moves
  // flank_clearance / cos(flank_angle) along the axis and the crests narrow
  // by twice that. A clearance that leaves too narrow a crest (under P/50) or no
  // core is refused.
  double radial_clearance = 0.0;
  double flank_clearance = 0.0;
  // Cut the profile; false: only the end chamfers (a cosmetic thread's).
  bool groove = true;
  // End chamfers (mitcad#304): before the profile, a cone is cut at the
  // chosen ends of each face, so that the first turn starts on the cone and
  // leaves no knife edge. An external thread's cone widens from
  // `chamfer_diameter` at the end into the material at `chamfer_angle` to
  // the axis, and everything outside it goes; an internal thread's (a
  // countersink) narrows from `chamfer_diameter` at the end, and
  // everything inside it goes. `chamfer_ends` holds per face (in the order
  // of `faces`) whether its low and its high end along the axis of the
  // face's cylinder get one; an end gets one only where the thread reaches
  // it and nothing of the body lies beyond it (a shaft's free end, a
  // hole's mouth). The cones' faces are named
  // <feature>:thread_chamfer_low(<face reference>) and
  // <feature>:thread_chamfer_high(<face reference>).
  // `low_runout` and `high_runout` (mitcad#1300): where that end of a
  // modelled straight thread's part lies inside its face (a partial
  // thread), the chamfer is the thread's run-out there: the grooves (and
  // what lies beyond the crest) go on past the end inside a cone at
  // `chamfer_angle` to the axis, for an internal thread narrowing from the
  // root (the major diameter) at the end to the face, for an external one
  // widening from its root (the minor diameter) to the face, so that they
  // fade out of the face with no flat wall. Ignored at an end the part
  // reaches, and with `flat_ends`.
  struct ChamferEnds {
    bool low = false;
    bool high = false;
    bool low_runout = false;
    bool high_runout = false;
  };
  bool chamfer = false;
  double chamfer_angle = 0.0;
  double chamfer_diameter = 0.0;
  std::vector<ChamferEnds> chamfer_ends;
  // A taper pipe thread (NPT, ISO 7-1; mitcad#733): `taper` above 0 is
  // how much every diameter changes per length along the axis (1/16), and
  // `major`, `minor` and `pitch_diameter` are the profile's where the
  // thread starts: the end of its part it is measured from, or over the
  // whole face the face's free end (nothing of the body beyond it) where
  // only one end is free, else the high end with `taper_high_end` and the
  // low end without. From there the diameters shrink into an internal
  // thread and grow along an external one. A cosmetic thread (`groove`
  // false) cuts the cone of an internal thread's minor diameter out of its
  // bore, or what lies outside the cone of an external thread's major
  // diameter off its shaft, over its part; the cone's faces are named
  // <feature>:thread_taper(<face reference>). A modelled one sweeps the
  // profile, its flanks square to the axis, along the tapered helix of the
  // pitch diameter, its angle placed as a straight thread's (the groove's
  // middle at the face's low end turned by `angle`). No end chamfers.
  double taper = 0.0;
  bool taper_high_end = true;
  // The ends as threads were cut before mitcad#1300 (an import whose
  // source program leaves them so): a modelled straight thread's grooves
  // run out only through ends with nothing of the body beyond them, and
  // stop flat at every other end, a cone or countersink that opens away
  // from the thread too; no run-outs along the chamfers at a partial
  // thread's ends inside its face.
  bool flat_ends = false;
  // A modelled straight thread's fade (mitcad#3136): `fade_ends` holds per
  // face (in the order of `faces`) whether the thread fades out past the
  // low and the high end of its part along the axis of the face's
  // cylinder. There the grooves (and what lies beyond the crest) go on
  // past the end of the part inside a cone that runs from the root at the
  // end to the face (or the crest where that lies further into the
  // material) `fade_length` past it, so that the grooves taper out to the
  // wall over that span along the axis. An end that fades must lie inside
  // the face with at least `fade_length` of the face past it; a fade that
  // would run past the face's end is refused. A fade takes the place of a
  // chamfer's run-out at its end and is cut with `flat_ends` too. Empty
  // (or `fade_length` 0): none. Not with a taper or without `groove`.
  struct FadeEnds {
    bool low = false;
    bool high = false;
  };
  double fade_length = 0.0;
  std::vector<FadeEnds> fade_ends;
  // A thread undercut (mitcad#3137: ISO 4755 on an external thread, a
  // blind tapped hole's recess of IS 1369-3), a groove turned about the
  // axis at an end of the thread's part, cut after the thread (also for a
  // cosmetic thread, `groove` false). `undercut_ends` holds per face (in
  // the order of `faces`) whether its part's low and its high end along
  // the axis of the face's cylinder get one. Where the part ends inside
  // the face the groove lies past that end, `undercut_width` long; where
  // the part reaches the face's end it takes the last `undercut_width` of
  // the face there (before a shoulder or a hole's bottom), the thread
  // running into it. Across the axis: from the face (or the thread's
  // crest, where that lies further into the material) at the groove's
  // thread side, a transition at `undercut_angle` to the axis down to
  // `undercut_diameter` (an external thread's groove is narrower than the
  // face, a hole's recess wider), then the bottom at that diameter to the
  // groove's far end, its corner there rounded by `undercut_radius` (0:
  // none), and a wall back to the face. The groove's faces are named
  // <feature>:thread_undercut(<face reference>). An undercut that runs past
  // the face's end, is wider than a thread that reaches the end, or is too
  // narrow or shallow for its transition and radius is refused. Empty: none.
  // Not with a taper.
  using UndercutEnds = FadeEnds;
  double undercut_width = 0.0;
  double undercut_diameter = 0.0;
  double undercut_radius = 0.0;
  double undercut_angle = 0.0;
  std::vector<UndercutEnds> undercut_ends;
  // How a modelled straight thread's grooves meet its undercut
  // (mitcad#5242). At an end with one, the undercut decides where they
  // end: they run on past the end of the part (or stop before the face's
  // end, where the part reaches it) through the groove's transition to a
  // tenth of a pitch past where the transition reaches the thread's root,
  // so that no flat wall is left before the groove, but never closer than
  // kRunOutClearance pitches to where the arc of the groove's corner starts
  // (the bottom's far end where it has no radius), so that the corner and
  // the shoulder or the hole's floor beyond it stay whole, also where the
  // bottom lies on the crest's side of the root. They neither run out
  // past the face's end nor along a chamfer's cone there. What lies beyond
  // the crest (a face outside an external thread's crest, inside an
  // internal one's) is cut away there to a tenth of a pitch past where the
  // transition reaches the crest (mitcad#5586), so that no fin of the face
  // is left between the crest and the transition. The undercut is
  // cut after them. `undercut_flat_ends` keeps them as they were cut
  // before (designs saved before it): stopped flat at an end of the part
  // inside the face, and run on through the groove where the part reaches
  // the face's end.
  bool undercut_flat_ends = false;
  // Rounded crests and roots (mitcad#4160; the Whitworth profile's, r =
  // 0.137329 P): above 0 the radius of the arcs. Each crest is one arc
  // tangent to both flanks whose top touches the crest diameter (an
  // external thread's major one, an internal thread's minor one), each
  // root two arcs tangent to the flanks that touch the root diameter, with
  // a flat between them where the diameters leave room for one. The flanks
  // follow from the arcs (`pitch_diameter` is not used); the diameters must
  // leave the flanks a length and the roots' arcs room. The grooves and
  // what lies beyond the crest are one tool whose turns meet at the crests'
  // tops (as the bodies stored in files keep such threads). 0: flat crests
  // and roots. A modelled straight thread of one start without extra
  // clearance only, not through a thin wall (`threaded_shell`).
  double rounding = 0.0;
  // A modelled thread's faces whole (mitcad#4833): the pieces of each of
  // its flanks, roots and crests, a turn each, joined into one face over
  // all the turns, and the edges between the same two faces along one
  // curve into one edge (detail::join_surface_pieces), as the bodies
  // stored in files keep threads; each joined face holds all its pieces'
  // names, so references to a piece find it. The geometry stays as it is.
  // Without it (by default) each turn's piece is a face of its own, which
  // later booleans near the thread take faster on (mitcad#343). Pieces
  // that do not lie on one surface stay as they are; the grooves' pieces
  // are joined first, then the crest's (the face's pieces), and a set
  // whose joined faces would not be valid keeps its pieces.
  bool whole_faces = false;
};

// The body with the threads. The thread's new faces (flanks, crests and
// roots) are named <feature>:thread(<face reference>), an undercut's
// <feature>:thread_undercut(<face reference>).
//
// The work is local: only the body's faces near the thread take part, so
// a thread on a body of thousands of faces takes about as long as on a
// small one. The tools of faces far apart from each other are built at
// once on all cores and applied together (mitcad#843,
// geometry/src/thread_options.hpp); the result is the one made face by
// face. Grooves of many turns (more than 128 over all the starts, mitcad#2973)
// are built and cut out of the body in batches of whole turns, one after
// another, so that the memory a thread takes does not grow with its
// length beyond its result: the faces and names are those of the grooves
// in one piece, the volume within the sweeps' accuracy (1e-6 mm).
ShapePtr modeled_thread(const Shape& body, const ThreadSpec& spec);

// The shell (a closed void) of `threaded`, the body `plain` with the
// modelled thread `spec` on it, whose wall `wall` thick is thinner than
// the thread is deep (mitcad#3733): the inside of the wall follows the
// thread, the offset of the threaded body `wall` into it with its corners
// sharp. `hollow_plain` is `plain` with the same shell (its void the offset
// of the plain body). The void is the plain body's void less the offsets
// of the thread's grooves: along the thread the offsets of each groove's
// flanks (the normal of a flank's screw surface leaves its axial plane, so
// each flank's offset is screwed back into that plane), root and crest
// swept by the screw motion a turn at a time, built as faces directly (a
// thread of thousands of turns takes seconds), and at the ends of the
// thread and wherever the plain body's void has other faces, local
// booleans with the plain body's void. Its faces are named
// <feature>:offset(<thread's faces' name>)#k along the thread and as the
// plain body's void names them elsewhere; the body's faces keep their
// names. Only an external straight modelled thread on one face, without
// end chamfers, fades or undercuts, is taken; others are refused in words.
ShapePtr threaded_shell(const std::string& feature, const Shape& threaded, const Shape& plain,
                        const Shape& hollow_plain, const ThreadSpec& spec, double wall);

} // namespace mitcad::geometry
