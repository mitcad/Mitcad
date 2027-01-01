# SPDX-License-Identifier: MIT
# The settings sync's table of defaults (mitcad#6355) against what the
# application stores for settings nobody changed, and for those changed and
# put back (mitcad#6438). Qt Core and Gui; what it calls is in test_app
# through the settings' own tests too.
target_sources(test_app PRIVATE tests/settings_defaults_6355.cpp
               browser/BrowserPreferences.cpp commands/HolePresets.cpp commands/JointNaming.cpp
               files/Print3d.cpp files/StartBrowser.cpp framework/AppSettings.cpp framework/CommandLayout.cpp
               framework/MessageBandTime.cpp framework/NavigationBarPins.cpp framework/QuickAccess.cpp framework/RibbonLabels.cpp
               sketch/BodyReferenceConstruction.cpp sketch/PointAlignmentSetting.cpp
               view/BodyEdgeLook.cpp view/ConstrainedCurveLook.cpp
               view/ProfileFillLook.cpp view/SelectionLook.cpp view/ViewLighting.cpp)
set_source_files_properties(tests/settings_defaults_6355.cpp PROPERTIES
  COMPILE_DEFINITIONS "MITCAD_TEST_SETTING_DEFAULTS=\"${PROJECT_SOURCE_DIR}/core/cloud/src/settings/defaults.tsv\"")
