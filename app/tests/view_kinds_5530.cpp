// SPDX-License-Identifier: MIT
// View › Show's finer kinds and its subassembly scope in the document
// snapshot (mitcad#5530, GitHub mitcad/Mitcad#1759): each construction
// feature and sketch has its own kind; a kind hidden in the whole design
// hides it everywhere, one hidden in an occurrence hides it there and
// below it only, never in another occurrence of the same component; the
// groups Construction and Sketches are shown while any of their kinds is,
// and their check marks are on while every kind is; Joints and
// Annotations hide the joints' frames and the design's annotations.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_kinds_5530.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Feature feature(const char* uid, const char* type, const char* component = "C1") {
  DocumentSnapshot::Feature made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(uid);
  made.type = QString::fromLatin1(type);
  made.component = QString::fromLatin1(component);
  made.status = QStringLiteral("ok");
  return made;
}

void kindsOfFeatures() {
  CHECK(DocumentSnapshot::viewKindOf(feature("F1", "construction_plane")) == QStringLiteral("planes"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F2", "construction_axis")) == QStringLiteral("axes"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F3", "coordinate_system")) == QStringLiteral("axes"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F4", "construction_point")) == QStringLiteral("points"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F5", "intersection_curve")) == QStringLiteral("curves"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F6", "sketch")) == QStringLiteral("planar_sketches"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F7", "spatial_sketch")) == QStringLiteral("sketches_3d"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F8", "joint_origin")) == QStringLiteral("origins"));
  CHECK(DocumentSnapshot::viewKindOf(feature("F9", "extrude")).isEmpty());
  CHECK(DocumentSnapshot::viewKinds(QStringLiteral("construction")).size() == 4);
  CHECK(DocumentSnapshot::viewKinds(QStringLiteral("sketches")).size() == 2);
  CHECK(DocumentSnapshot::viewKinds(QStringLiteral("planes")) == QStringList{QStringLiteral("planes")});
}

void wholeDesign() {
  DocumentSnapshot snapshot;
  const DocumentSnapshot::Feature plane = feature("F1", "construction_plane");
  const DocumentSnapshot::Feature axis = feature("F2", "construction_axis");
  const DocumentSnapshot::Feature sketch = feature("F6", "sketch");
  const DocumentSnapshot::Feature sketch3d = feature("F7", "spatial_sketch");
  CHECK(!snapshot.kindHidden(plane) && !snapshot.kindHidden(sketch));
  // Planes alone: the axes stay, Construction is still partly shown.
  snapshot.hiddenKinds = {QStringLiteral("planes")};
  CHECK(snapshot.kindHidden(plane));
  CHECK(!snapshot.kindHidden(axis));
  CHECK(snapshot.kindShownAt(QStringLiteral("construction")));
  CHECK(!snapshot.kindShownAt(QStringLiteral("planes")));
  // 3D sketches alone: the planar ones stay.
  snapshot.hiddenKinds = {QStringLiteral("sketches_3d")};
  CHECK(snapshot.kindHidden(sketch3d));
  CHECK(!snapshot.kindHidden(sketch));
  // Annotations and Joints.
  CHECK(snapshot.annotationsShown());
  snapshot.hiddenKinds = {QStringLiteral("annotations"), QStringLiteral("joints")};
  CHECK(!snapshot.annotationsShown());
  DocumentSnapshot::Feature joint = feature("F10", "joint");
  snapshot.shownJoints.insert(joint.uid);
  CHECK(!snapshot.jointDrawn(joint));
  snapshot.hiddenKinds.clear();
  CHECK(snapshot.jointDrawn(joint));
}

void oneSubassembly() {
  DocumentSnapshot snapshot;
  const DocumentSnapshot::Feature plane = feature("F1", "construction_plane");
  const DocumentSnapshot::Feature axis = feature("F2", "construction_axis");
  // Planes hidden in O1 and below it.
  snapshot.scopedKinds.insert(QStringLiteral("O1"), {QStringLiteral("planes")});
  CHECK(!snapshot.kindHidden(plane)); // not in the whole design
  CHECK(snapshot.kindHidden(plane, QStringLiteral("O1")));
  CHECK(snapshot.kindHidden(plane, QStringLiteral("O1/O4")));
  CHECK(snapshot.kindHidden(plane, QStringLiteral("O1/O4/O7")));
  // The same component placed elsewhere, and an occurrence whose uid only
  // starts alike.
  CHECK(!snapshot.kindHidden(plane, QStringLiteral("O2/O4")));
  CHECK(!snapshot.kindHidden(plane, QStringLiteral("O12")));
  CHECK(!snapshot.kindHidden(plane, QString()));
  CHECK(!snapshot.kindHidden(axis, QStringLiteral("O1/O4")));
  // Hidden above O1/O4: showing it there would bring nothing back; not
  // above O1 itself, where it is hidden.
  CHECK(snapshot.kindHiddenAbove(QStringLiteral("planes"), QStringLiteral("O1/O4")));
  CHECK(!snapshot.kindHiddenAbove(QStringLiteral("planes"), QStringLiteral("O1")));
  CHECK(!snapshot.kindHiddenAbove(QStringLiteral("construction"), QStringLiteral("O1/O4")));
  // The whole design's kinds are above every occurrence.
  snapshot.hiddenKinds = {QStringLiteral("axes")};
  CHECK(snapshot.kindHiddenAbove(QStringLiteral("axes"), QStringLiteral("O2")));
  CHECK(snapshot.kindHidden(axis, QStringLiteral("O2")));
}

} // namespace

int viewKinds5530Tests() {
  failures = 0;
  kindsOfFeatures();
  wholeDesign();
  oneSubassembly();
  return failures;
}
MITCAD_UNIT_TEST(viewKinds5530Tests);
