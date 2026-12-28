// SPDX-License-Identifier: MIT
#pragma once

// The ids of Wing Structure's inputs (WingStructureInputs.hpp, mitcad#7196),
// shared by the panel, its definition and the tests. A row's inputs start
// with its list's word: rib_ (rib groups), own_ (single ribs), spar_.

#include <QString>

namespace mitcad::cmd::wingstructure {

inline const QString kSource = QStringLiteral("source");
inline const QString kShowWing = QStringLiteral("show_wing");
inline const QString kWingShown = QStringLiteral("wing_shown"); // no input: the edited one's wing was shown
inline const QString kPanelsUse = QStringLiteral("panels_use");
inline const QString kPanels = QStringLiteral("panels");
inline const QString kSides = QStringLiteral("sides");
inline const QString kPanel = QStringLiteral("panel"); // a row's of a list of panels

inline const QString kRibs = QStringLiteral("ribs");
inline const QString kRibId = QStringLiteral("rib_id"); // no input
inline const QString kRibName = QStringLiteral("rib_name");
inline const QString kRibPanelsUse = QStringLiteral("rib_panels_use");
inline const QString kRibPanels = QStringLiteral("rib_panels");
inline const QString kRibDistribution = QStringLiteral("rib_distribution");
inline const QString kRibSpacing = QStringLiteral("rib_spacing");
inline const QString kRibCount = QStringLiteral("rib_count");
inline const QString kRibPositions = QStringLiteral("rib_positions");
inline const QString kRibExtra = QStringLiteral("rib_extra");
inline const QString kRibLastPlace = QStringLiteral("rib_last_place"); // no input: the last place's number
inline const QString kPlaceId = QStringLiteral("id"); // a place's of the two lists, no input
inline const QString kPlaceBy = QStringLiteral("by");
inline const QString kPlaceRatio = QStringLiteral("ratio");
inline const QString kPlaceDistance = QStringLiteral("distance");
inline const QString kRibThickness = QStringLiteral("rib_thickness");
inline const QString kRibMaterial = QStringLiteral("rib_material");
inline const QString kRibRoot = QStringLiteral("rib_root");
inline const QString kRibTip = QStringLiteral("rib_tip");
inline const QString kRibBoundary = QStringLiteral("rib_boundary");
inline const QString kRibDoubled = QStringLiteral("rib_doubled");
inline const QString kBoundary = QStringLiteral("boundary");
inline const QString kRibDoubleGap = QStringLiteral("rib_double_gap");
inline const QString kRibStartOffset = QStringLiteral("rib_start_offset");
inline const QString kRibEndOffset = QStringLiteral("rib_end_offset");
inline const QString kRibExclude = QStringLiteral("rib_exclude");
inline const QString kRib = QStringLiteral("rib");

// The inputs a rib group and a single rib both have, after rib_ or own_.
inline const QString kRibPrefix = QStringLiteral("rib_");
inline const QString kOwnPrefix = QStringLiteral("own_");
inline const QString kThickness = QStringLiteral("thickness");
inline const QString kMaterial = QStringLiteral("material");
inline const QString kMode = QStringLiteral("mode");
inline const QString kOrientation = QStringLiteral("orientation");
inline const QString kOrientationSpar = QStringLiteral("orientation_spar");
inline const QString kOrientationAngle = QStringLiteral("orientation_angle");
inline const QString kChordStart = QStringLiteral("chord_start_ratio");
inline const QString kChordEnd = QStringLiteral("chord_end_ratio");
inline const QString kLeadingSetback = QStringLiteral("leading_edge_setback");
inline const QString kTrailingSetback = QStringLiteral("trailing_edge_setback");
inline const QString kClearance = QStringLiteral("clearance");
inline const QString kUpperAllowance = QStringLiteral("upper_allowance");
inline const QString kLowerAllowance = QStringLiteral("lower_allowance");

inline const QString kOverrides = QStringLiteral("overrides");
inline const QString kOwnRib = QStringLiteral("own_rib");
inline const QString kOwnCutouts = QStringLiteral("own_cutouts");
inline const QString kSpar = QStringLiteral("spar");
inline const QString kCutout = QStringLiteral("cutout");

inline const QString kSpars = QStringLiteral("spars");
inline const QString kSparId = QStringLiteral("spar_id"); // no input
inline const QString kSparName = QStringLiteral("spar_name");
inline const QString kSparType = QStringLiteral("spar_type");
inline const QString kSparPrefix = QStringLiteral("spar_"); // its sizes, as the definition names them
inline const QString kSparMaterial = QStringLiteral("spar_material");
inline const QString kSparStart = QStringLiteral("spar_start_"); // an end's inputs: panel, at, at_ratio, …
inline const QString kSparEnd = QStringLiteral("spar_end_");
inline const QString kAt = QStringLiteral("at");
inline const QString kAtRatio = QStringLiteral("at_ratio");
inline const QString kAtDistance = QStringLiteral("at_distance");
inline const QString kChord = QStringLiteral("chord");
inline const QString kChordRatio = QStringLiteral("chord_ratio");
inline const QString kChordDistance = QStringLiteral("chord_distance");
inline const QString kSparVertical = QStringLiteral("spar_vertical");
inline const QString kSparOffset = QStringLiteral("spar_offset");
inline const QString kSparRotation = QStringLiteral("spar_rotation_angle");
inline const QString kSparPath = QStringLiteral("spar_path");
inline const QString kSparCurves = QStringLiteral("spar_curves");
inline const QString kSparChain = QStringLiteral("spar_chain");
inline const QString kFollowSweep = QStringLiteral("spar_follow_sweep");
inline const QString kFollowDihedral = QStringLiteral("spar_follow_dihedral");
inline const QString kFollowTwist = QStringLiteral("spar_follow_twist");
inline const QString kSparGiven = QStringLiteral("spar_vertical_given"); // no input: the stored one names its height
inline const QString kSparCutout = QStringLiteral("spar_cutout");
inline const QString kSparClearance = QStringLiteral("spar_clearance");

inline const QString kSkinUpper = QStringLiteral("skin_upper");
inline const QString kSkinLower = QStringLiteral("skin_lower");
inline const QString kOutput = QStringLiteral("output");
inline const QString kSourceUse = QStringLiteral("source_use");
inline const QString kMinimumMaterial = QStringLiteral("minimum_material");

inline const QString kFindings = QStringLiteral("findings");
inline const QString kLostRib = QStringLiteral("lost_rib");
inline const QString kView = QStringLiteral("view");
inline const QString kViewPanel = QStringLiteral("view_panel");
inline const QString kViewRib = QStringLiteral("view_rib");

// What is highlighted, no input: "group:r1", "rib:r1:p1.3|6" or "spar:s1".
inline const QString kMarked = QStringLiteral("marked");
// Not empty while a line of Findings highlights it, no input.
inline const QString kMarkedFinding = QStringLiteral("marked_finding");
// The list whose selected row is highlighted, or was before a line of Findings
// was chosen, no input.
inline const QString kMarkedList = QStringLiteral("marked_list");
// The edited feature, no input: a query reads its parameters as its own.
inline const QString kFeature = QStringLiteral("feature");
// No input: the fields of the stored definition that say no more than what is
// meant without them ("sides skin"), so that OK writes them back.
inline const QString kGiven = QStringLiteral("given");

// Choices' values that are none of the definition's.
inline const QString kAll = QStringLiteral("all");
inline const QString kChosen = QStringLiteral("chosen");
inline const QString kInherited = QStringLiteral("__inherited"); // the group's, the spar's
inline const QString kNoMaterial = QStringLiteral("__none");
inline const QString kByRatio = QStringLiteral("ratio");
inline const QString kByDistance = QStringLiteral("distance");

} // namespace mitcad::cmd::wingstructure
