<!-- SPDX-License-Identifier: MIT -->
# The component search in the interface's language (mitcad#7930)

The search field of Insert from Library and of the component picker
([library-search.md](library-search.md)) takes
words of the interface's language beside English ones. The components' names
stay in English. What the words find is the model's work
([the API reference](../../core/model-api/src/reference/linked-designs.md#searching-components));
the words are data
([docs/translations.md](../../docs/translations.md#words-of-the-component-search)).

- `searchQuestion` (`app/library/PartSearch.hpp`) makes every question that has
  the field's text: `library_search` in Insert from Library
  (`LibraryBrowser::readSearch`), `library_match` for the Community components
  (`LibraryBrowser::matched`) and for the picker's own list
  (`PartGrid::matchSearch`). It adds `language`, the language in use.
- **MitCad Cloud** knows English words only and wants every word of a question.
  So it is asked for the user's words and then, a question each, for the English searches that
  they stand for: `cloudSearches` reads them from the answer's `cloud_texts`, four at the most
  beside the user's own. `CommunityCatalogue::next` asks them in the group shown first and then in the
  whole catalog, and `take` keeps each component once. English words are one question, as before,
  unless one of them is a word of the language too (the French *joint*, a gasket).
- The log's `Library browser: Community catalog "<words>" in …` names the words of each question.

Tests: `part_picker_data` (what is asked for) and `cloud_library_data` (the
catalog's questions) of `app.unit`, `tools/ui-library-search-language-test.sh`
(the window in Finnish), `core.vcs.library` (what is found).
