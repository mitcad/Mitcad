# SPDX-License-Identifier: MIT
# The Browser's fold control under the pointer (mitcad#3257): a panel's
# folder row painted with the pointer on its name and on the control, in the
# Docked, the Floating Card and the Floating Rows layout. Qt Widgets on the
# offscreen platform; the panel, the chrome style and the panels' row style
# come with tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_fold_hover.cpp)
