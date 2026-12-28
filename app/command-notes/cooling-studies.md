<!-- SPDX-License-Identifier: MIT -->
# Cooling studies have no commands yet (mitcad#6431)

A study of the kind `cooling` ([the API
reference](../../core/model-api/src/reference/simulation.md#simulation-studies-cooling))
is made, solved and read through the JSON commands, the MCP server and
`mitcad-cli`. The Simulate workspace has no tab, panel or picture of it: they are
built once their design is decided. Until then New Study does not offer the kind.

The Browser lists a study made that way under Simulation Studies, and its tooltip
names the cooling (`app/browser/BrowserPanel.cpp`, mitcad#7063).
