<!-- SPDX-License-Identifier: MIT -->
# What the simulation studies are called (mitcad#7166)

Four kinds have another name in the app than in the files and the API. Only
texts and the default names of new studies follow the app's name.

| Kind | In the app | Its tab | A new study |
|---|---|---|---|
| `aerodynamics` | Aircraft | Aircraft (`SIMULATE_AERODYNAMICS`) | Aircraft1 |
| `airflow` | External Flow (mitcad#7164) | External Flow (`SIMULATE_AIRFLOW`) | ExternalFlow1 |
| `drop` | Drop Test | Drop Test (`SIMULATE_DROP`) | DropTest1 |
| `topology` | Topology Optimization | Topology, for its width (`SIMULATE_TOPOLOGY`) | Topology1 |

- **Nothing stored or scripted changes**: the kinds, their objects, the results'
  keys and files, the queries, the command ids (`simulate.aerodynamics_results`)
  and the layout names keep the older words. A study called Aerodynamics1 or
  Drop1 keeps its name and its current results.
- **Default names**: `simulate::nextStudyName` (`simulate/StudyNames.cpp`) for New
  Study and `Document::next_simulation_name` for a study added without a name.
  Both give the same words; a kind with a name of its own is added to both, and
  to the tests of both.
- **In a sentence**: "an aircraft study", "a drop test", "a topology
  optimization". The word aerodynamics stays where a text means the science.
- **The Aircraft tab's tooltip** sends other shapes to the flow study's tab by the
  name that tab shows (`displayName`).
- **Command search**: `search::otherNames` has a row for New Study with every
  type's name, former name and the field's terms (impact, harmonic response, random
  vibration), and one for each of a study's own commands with its own.
- **Tests**: `study_names`, `command_search` and
  `command_search_places` in app.unit; the UI test `ui-simulate-aerodynamics`
  makes Aircraft2 with New Study; the model's
  `new_studies_are_named_as_the_app_calls_them` and
  `a_study_with_the_former_name_opens_with_its_results` (one for an aircraft, one
  for a drop test).
