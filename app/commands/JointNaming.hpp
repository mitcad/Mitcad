// SPDX-License-Identifier: MIT
#pragma once
// Joints and Motion Links named after their type (mitcad#5485, GitHub
// mitcad/Mitcad#1751; app/COMMANDS.md "Joints and motion links named after
// their type"): Preferences > Assembly's check boxes, off by default, and
// the options the Joint and Motion Link commands send with them. With the
// first of a pair on, a new feature is named after its type (Revolute1,
// RackPinion1; add_feature's `name_by_kind`); with its second on too, an
// edit that changes the type renames it while its name is automatic
// (edit_feature's `follow_kind`). The second does nothing while the first
// is off, and Preferences disables it then. The names are the model's.
#include <QJsonObject>

class QCheckBox;
class QWidget;

namespace mitcad {

// Which features: Joint's, or Motion Link's.
enum class KindNaming { Joints, MotionLinks };

// The saved check boxes (settings "assembly/jointNamesByType",
// "assembly/jointNamesFollowType", "assembly/motionLinkNamesByType",
// "assembly/motionLinkNamesFollowType"), false when never saved.
bool namesByType(KindNaming which);
bool namesFollowType(KindNaming which);
void setNamesByType(KindNaming which, bool on);
void setNamesFollowType(KindNaming which, bool on);

// Adds `name_by_kind` to a new feature's add_feature command while the
// first check box is on.
void addKindNaming(QJsonObject& command, KindNaming which);
// Adds `follow_kind` to an edit's edit_feature command while both are on.
void addKindFollowing(QJsonObject& command, KindNaming which);

// Preferences > Assembly's four check boxes, two by two in `box` (Joints
// on the left, Motion Links on the right; each one's second under its
// first, indented, so the page takes two rows: it fits a 1366 x 768
// screen; Motion Links under Joints in a narrow Preferences dialog),
// checked as saved. A second is enabled only while its first is
// checked.
struct KindNamingChecks {
  QWidget* box = nullptr;
  QCheckBox* jointsByType = nullptr;
  QCheckBox* jointsFollow = nullptr;
  QCheckBox* linksByType = nullptr;
  QCheckBox* linksFollow = nullptr;
};
KindNamingChecks kindNamingChecks();
// Saves the check boxes as they are; whether a saved value changed.
bool applyKindNamingChecks(const KindNamingChecks& checks);

} // namespace mitcad
