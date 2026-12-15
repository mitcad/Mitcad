// SPDX-License-Identifier: MIT
#pragma once

// Knurls (mitcad#4614): a modelled knurled surface on cylindrical faces, in
// the forms of DIN 82 and ISO 13444: straight (RAA), diagonal left or right
// (RBL, RBR) and crossed with raised or sunken points (RGE, RGV).

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// Lengths in millimetres, angles in radians.
enum class KnurlForm {
  // Grooves along the axis (RAA).
  Straight,
  // Grooves winding as a left-hand thread's (RBL) or a right-hand one's
  // (RBR), at `angle` to the axis.
  DiagonalLeft,
  DiagonalRight,
  // Both diagonal sets crossing: the material keeps what both leave, raised
  // points (RGE), or what either leaves, sunken points (RGV).
  CrossedRaised,
  CrossedSunken,
};

// One face's knurl: the face (a reference, all its pieces), the grooves of
// each set round it (the teeth that close round the face) and their depth
// below the face.
struct KnurlFace {
  std::string face;
  int teeth = 0;
  double depth = 0.0;
};

// The grooves, developed onto the face (the cylinder unrolled flat), are
// V's of 90 degrees with sharp roots, `depth` deep; the teeth between them
// keep a flat on the face's own cylinder, as wide as the spacing less the
// groove (the model makes it a tenth of the pitch). Over a band of the face
// across the axis the material becomes exactly the knurl: the whole face,
// or `length` from `offset` measured from the end the cylinder's axis
// points to (`high_end`) or from the other end. The grooves end in flat
// walls across the axis at the band's ends (open where the band reaches a
// free end of the body). The first groove of each set lies at the face's
// reference direction (the world X axis projected across the axis; Y for
// axes near X).
struct KnurlSpec {
  std::string feature;
  KnurlForm form = KnurlForm::Straight;
  // The grooves' angle to the axis for the diagonal and crossed forms
  // (more than 0, under 60 degrees); ignored for a straight knurl.
  double angle = 0.0;
  std::vector<KnurlFace> faces;
  bool full_length = true;
  double length = 0.0;
  double offset = 0.0;
  bool high_end = true;
};

// The knurled body and the knurled bands alone (the panel's preview).
struct Knurled {
  ShapePtr body;
  ShapePtr band;
};

// The body with the knurls. Each band is built at once as faces over the
// developed face (no pattern of groove cuts): the faces of one tooth column
// along the grooves, the others that column turned about the axis. The
// teeth's flats lie on the face's own cylinder, exactly; the flanks are
// within 1e-7 mm of their screw surfaces. The band's ring of material is
// cut out of the body and the knurled band glued in its place. Faces of the
// knurl are named <feature>:knurl(<face reference>)#k (k counting round the
// axis column by column), the grooves' end walls
// <feature>:knurl_end_low(<face reference>) and ..._high(...). Refused in
// words: a face that is not cylindrical or is a hole's wall, a band past
// the face's ends, grooves too deep for their spacing, and material under
// the face that is not whole all round the band (a flat, a cross hole or a
// wall thinner than the knurl is deep). The body is not changed.
Knurled knurl(const Shape& body, const KnurlSpec& spec);

} // namespace mitcad::geometry
