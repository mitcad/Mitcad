// SPDX-License-Identifier: LGPL-2.1-only WITH OCCT-exception-1.0
// W-251: nothing of this is compiled. It is what Kudeflux does not let go of a deleted
// trial (its troubles 47 and 130): delete this file once it can be.
// W-987 tried it, last at k6723: after delete() and release() it stays a draft with the words
//   "REPAIR 96 callers or keep the old one beside it: ShapeUpgrade_UnifySameDomain
//   (was ShapeUpgrade_UnifySameDomain::ShapeUpgrade_UnifySameDomain, is
//   ShapeUpgrade_UnifySameDomain::ShapeUpgrade_UnifySameDomain)"
// and done() answers "Not finished: these files wait in draft: p1
// geometry/tests/port/left_over_of_w251.hpp (interface)." The callers it lists use OCCT's
// own constructor, by its header; no file includes this one.
#if 0
ShapeUpgrade_UnifySameDomain::ShapeUpgrade_UnifySameDomain(const TopoDS_Shape& aShape,
                                                           const bool          UnifyEdges,
                                                           const bool          UnifyFaces,
                                                           const bool          ConcatBSplines)
{
}
#endif
