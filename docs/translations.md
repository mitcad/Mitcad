# Interface languages

MitCad's interface is written in English, the source language of every text. It can also
show Finnish, Brazilian Portuguese (`pt_BR`, mitcad#2652), Spanish (`es`, mitcad#2654),
Italian (`it`, mitcad#2656), Japanese (`ja`, mitcad#2655), Simplified Chinese (`zh_CN`,
mitcad#2650), Ukrainian (`uk`, mitcad#2657), German (`de`, mitcad#2653), French (`fr`,
mitcad#2651), Polish (`pl`, mitcad#3005), Hungarian (`hu`), Czech (`cs`), Korean (`ko`),
European Portuguese (`pt_PT`), Bulgarian (`bg`), Romanian (`ro`), Croatian (`hr`), Greek
(`el`), Dutch (`nl`), Irish (`ga`), Latvian (`lv`), Maltese (`mt`), Lithuanian (`lt`),
Swedish (`sv`), Slovak (`sk`), Slovenian (`sl`), Danish (`da`), Estonian (`et`), Turkish (`tr`, mitcad#4513)
and Vietnamese (`vi`, mitcad#5655).
Users choose the language in Preferences › General › Language ([user guide](user-guide/preferences-and-diagnostics.md#language)).

## How it works

- **Texts.** Every user-facing text in `app/` goes through Qt's `tr()`,
  `QCoreApplication::translate()` or `QT_TRANSLATE_NOOP()`. The ribbon's
  tabs, groups and menu subgroups are named by ids in code ("SHEET PARTS",
  "Machine Elements"); their shown names are the context `RibbonName`
  (`displayName` in `app/framework/Ribbon.cpp`). A command's short label
  under its button (`CommandDef::shortLabel`, Preferences › Appearance ›
  Toolbar labels) is the context `RibbonLabel`.
- **One English word, two meanings.** A context holds one translation of
  a text, so an English word that means two things in one context gets a
  context of its own for the second meaning, used in the lookup as in the
  extraction (mitcad#4598): Drawing's short label Finish (a surface
  finish) is `DrawingRibbonLabel`, apart from Sketch's Finish
  (`RibbonLabel`, ending the sketch); Linear Dimension's short label
  Linear is `DimensionRibbonLabel`, apart from Linear Component's
  (`RibbonLabel`, mitcad#7970); Freeze Projection's short label Freeze is
  `SketchRibbonLabel`, apart from the drafting command that freezes a
  layer (`RibbonLabel`); a weld's Bead (Weld's input and the
  welds list's column) is `WeldLabel`, apart from the sheet-metal command
  Bead (`QObject`); the welds list names a fillet weld with the weld
  symbol's word (`DrawingTools` + `Fillet`), apart from the Fillet command
  (`QObject`, an edge rounding). Or the second meaning gets a
  disambiguation in the same context (mitcad#7057): a bearing's Flange is
  `QObject::tr("Flange", "bearing")`, apart from the sheet-metal command
  Flange. The panels' Pitch (mitcad#7614) is a thread's, a helix's and a
  coil's without one, and has one where it is something else:
  `"a roof's slope"`, `"a view's turn up or down"` and
  `"the spacing of a row"` (welds, holes, a knurl's teeth).
  The Hole panel's Interference (`"press fit"`) and Ribs (`"crush ribs"`)
  are apart from the inspection Interference and from a wing's and a
  boss's Ribs (mitcad#7947). In `Choice`, Fillet is Weld's type, a fillet
  weld, and with `"inside edges"` the inside edges of the Fillet command's
  Topology, in the word that Rounded and Fillet has for them there; the
  tooltip of Topology names it alike. Interference in the context `WhereUsedField`
  is the Hole panel's field and has its word, not the inspection's
  (mitcad#7949).
- **The word of the trade, not the everyday one.** A name translates what
  the command does in its trade, not the English word's commonest sense
  (mitcad#4876): Turn Roughing is rough turning on a lathe, not "rotate";
  a Render workspace shot is a camera's shot, not a gunshot; a solid's or
  a cell grid's Web is a wall, not the World Wide Web. The glossaries below
  name these terms where a language got them wrong.
- **Room under an icon.** A label under a toolbar icon is elided past two
  and a half icons (`ribbonLabelWidthLimit`: 75 px at the Floating
  layout's 30 px icons and Icon size 100 %, in the labels' font, 0.85 of
  the interface font; 93 px on macOS, whose system font is wider). A translation that does not fit there gets a
  shorter word that keeps the glossary's term, such as its head noun or
  a common abbreviation; where only the short label is too long and the
  command's name says what it does in more words, the command gets a short
  label of its own (`RibbonLabel`) and the name stays whole elsewhere
  (mitcad#4800: Sheet Parts' Bead, whose name in several languages
  describes the formed rib in two words; mitcad#4842: every name that
  fits in English but not in a language, such as Revolve, Midplane, Gear
  Drive, Casework, Turn Roughing or Fix/Unfix, whose English label is the
  name itself; mitcad#5039: the same for every other command, as a user
  can pin any command to the toolbar). The unit test `ribbon_label_fit`
  checks, in every language, the label of every command of the default
  layout (its tabs, its menus and its commands on no toolbar: its own
  short label, else the table's, else its name), every short label, the
  buttons the code adds (the cut sheet's, the Select group's filters) and
  the Render workspace's buttons, wherever the English label is whole
  (mitcad#4842, mitcad#5039). It reads each command's name and own short
  label from a list the build writes from the commands' definitions
  (`tools/command-labels/command-labels.py`); a command whose definition
  the scan does not read (a name made at run time from a table) is added
  to the test's own list (`kCommandTexts`), else the test fails naming it.
  A new command whose translated name is too long somewhere gets a short
  label in the table `kShortLabels`, whose English text is its name.
  Whether the English label is whole depends on the platform's interface
  font: the test measures Linux's (Noto Sans on the Linux gate), macOS's,
  and on Windows Segoe UI, which it reads from the system's font folder
  (Qt's offscreen platform there has no fonts of its own). A name whole
  in English only in the narrower font, such as Turn View Down or Check
  Geometry in Segoe UI, gets its short label in the table
  `kEdgeNameLabels` instead: there the English label need not be whole
  in every font, and the scan lists it as the command's own short label.
  In Japanese and Chinese each character takes about 10 px there, so a
  label has at most seven; a Korean syllable takes about 9 px. The
  Assembly tab's groups fit a 1024 px wide window in every language
  (mitcad#7585, the same unit test on Linux and Windows): its labels are
  short enough together, not only each one.
- **A short label follows its command's name.** A short label says what
  its command's name says, in the name's term or a short form of it (its
  head noun, a common abbreviation), never an older or other wording: when
  a name is corrected, its short label is corrected with it (mitcad#5093:
  after mitcad#5062 corrected the names in Danish, Swedish, Dutch, Slovak,
  Slovenian, Lithuanian, Latvian and Estonian, their short labels of Hem,
  Turntable, Balloon, Orthographic, Tutorials, Router Edge and some 400
  more took the names' terms). It is no other command's caption on the
  Drawing tab, whose sketch tools have the drawing's own tools' icons
  (mitcad#6451; `ribbon_label_fit` compares them in every language): not
  "Hatch" for Hatch Fill. No two buttons of the Assembly tab have the same
  caption either (mitcad#7591, the same test): Drive and Animate, Joint
  and Constraint each keep the word of their own command's name.
- **Catalogues.** Each language has a Qt Linguist file
  `app/translations/mitcad_<code>.ts` and a line in
  `app/translations/languages.txt`: its code and its baseline of unfinished
  entries; its `model_<code>.ts` holds the model's messages (below). The `.ts` files are the source of truth for translations; nothing
  else holds translated text.
- **Build.** `cmake/Translations.cmake` reads the list, prepares each `.ts`
  (`tools/translations`, `prepare`: a context-free copy of every translated
  message is added, see below) and compiles it with Qt's `lrelease`
  (finished entries only) into `<build>/translations/mitcad_<code>.qm`,
  beside Qt's own `qtbase_<code>.qm` (Qt's standard dialogs and buttons,
  from Qt's translations module, BSD-3-Clause) where Qt has one. Where Qt
  has none, or its catalogue lacks texts, MitCad's `qt_dialogs_<code>.ts`
  supplies them (merged into `qtbase_<code>.qm`), among them the macOS
  application menu's (`MAC_APPLICATION_MENU`, `QCocoaMenuItem`,
  `QCocoaTheme`), which only `app.ui-macos-language-<code>` looks up. A build
  tree copies them into `translations/` beside `mitcad`; the packages carry
  them: `bin/translations` in the Windows installer and zip,
  `usr/share/mitcad/translations` in the AppImage,
  `Contents/Resources/translations` in the macOS bundle.
- **Start-up.** `app/framework/Language.cpp` chooses the language before
  any window is made: `--language <code>`, else the environment variable
  `MITCAD_LANGUAGE`, else the preference (`interface/language`), else
  Automatic: the system's first UI language when MitCad has it, otherwise
  English. A code without a catalogue is English. It installs MitCad's
  catalogue and Qt's, and logs `Language: fi (--language)` (or
  `(MITCAD_LANGUAGE)`, `(preference)`, `(automatic: the system's first
  language is fi-FI)`). Where no folder with catalogues is found the line
  names the folders searched (mitcad#7064). A change of the preference
  applies at the next start.
- **English fallback.** A text the catalogue has not translated shows in
  English, so a partly translated language works.
- **Contexts.** Qt looks a text up by its context (the class of `tr()`)
  and its source. Where the context at run time is not the one `lupdate`
  saw in the source (a class without `Q_OBJECT` whose `tr()` is its base
  class's, a file's own `tr()` helper with a fixed context), the text is
  still found: each compiled catalogue has a context-free copy of its
  translations (`MitCad.AnyContext`), which MitCad asks after Qt's own
  catalogue. Key names (`QShortcut`, `QKeySequence`) never take it. Where
  the same source has different translations in different contexts, a
  call that names its context explicitly
  (`QCoreApplication::translate("MaterialTool", "Other")`) is filed under
  that context and finds its own. Code outside a `Q_OBJECT` class that
  translates many texts declares a class of its own with the context it
  wants and calls its `tr()` by name, which `lupdate` follows
  (mitcad#1472):

  ```cpp
  struct Text {
    Q_DECLARE_TR_FUNCTIONS(DrawingTools)
  };
  const QString name = Text::tr("Hole Table");
  ```

  Not a free function named `tr()` with a fixed context of its own:
  `lupdate` files its texts under the enclosing namespace (`mitcad`,
  `mitcad::cam`) or, in a member function, under the class, and they are
  found only through the context-free copy. A file's own helper keeps the
  context of the namespace it is in
  (`QCoreApplication::translate("mitcad::cam", text)` in `mitcad::cam`),
  and is used only from free functions there; [the context
  check](#the-context-check) fails on any other. A class without `Q_OBJECT` whose own code calls
  `tr()` (a `QDialog` or `QWidget` of a single file) declares the context
  `lupdate` gives it, its name with its namespaces
  (`Q_DECLARE_TR_FUNCTIONS(mitcad::CommentsWindow)`), or its `tr()` is its
  Qt base class's (mitcad#1473). A text kept in a table and translated
  later is marked `QT_TRANSLATE_NOOP("<context>", "…")` with the context
  the later call looks it up in.
- **Fixed choices.** The labels of a command's fixed choices (a panel's
  drop-down or buttons) are given in English in the command definitions
  and translated as the panel shows them, in the context `Choice`; each is
  listed for the catalogues in `kChoiceNames`
  (`app/framework/CommandPanel.cpp`) or in a list of the defining file's
  own (`k<File>ChoiceNames`). A new label is marked
  `QT_TRANSLATE_NOOP("Choice", "…")` in the same change; a label with a
  disambiguation is translated where it is given, with
  `QCoreApplication::translate("Choice", "…", "<disambiguation>")` (a
  hole's medium fit Normal, apart from the Normal of a direction normal to
  a face; mitcad#5197). A
  fixed label is never translated in a context of its own (`tr()`,
  `QObject::tr()`, `Text::tr()`; mitcad#2737): the panel shows a label
  whose translation differs from its English as it is, but a translation a
  language spells as the English ("Horizontal" in French) looks like an
  untranslated label and is looked up in `Choice` again, where it is
  missing. Lists made from model data give their English names too (the
  physical materials as choices: `physicalMaterialSources`, marked in
  `Choice` beside their `MaterialName` entries). A text outside the panel
  that names the choice made takes the panel's translation
  (`cmd::shownLabel`, `choiceText`); a log keeps the English label
  (`cmd::label`). Run-time labels (a design's names, a text made with
  `arg()`) are shown as they are. The options of a choice that follow
  other inputs (`InputDef::withChoices`) are shown as the command gives
  them, untranslated by the panel, because such a list mixes the
  command's words with names users gave (mitcad#3938): the command gives
  its own words translated, `QCoreApplication::translate("Choice", "…")`
  for a literal (Hole's Placement, `commands/HoleChoices.hpp`),
  `cmd::shownChoices` for a fixed table it copies (Loft's end
  conditions, the Constraint types) or for the model's English titles
  (Hole's Fit), and leaves the names users gave (a preset's, a
  machine's, a material's) as they are. The ctest `repo.choice-labels`
  (`tools/choice-labels`, a source scan run with `python3 -I`, no build
  needed) fails on a literal label of a fixed choice list in `app/` that is
  not marked in `Choice` or is translated in another context, and
  `repo.choice-labels-self-test` checks the scan on planted sources
  (mitcad#2362). The app.unit test `choice_label_catalogues` (no window,
  about a second) looks every text the panels look up in `Choice` up in
  every catalogue of `languages.txt` as the panel does: the labels the
  scan finds in the sources (`check-choice-labels.py --labels`, written at
  the build) and the lists made from model data; a translation only in
  another context or in the context-free copy counts as none.
- **English names.** MitCad remembers the English source of each text the
  catalogue translated (`englishText`): the command search finds a command
  by its shown name and by its English name. A text the catalogue
  translated as its very English source (French "Horizontal") counts as
  translated too (`translatedText`, mitcad#2651): a choice label or a
  model message is not looked up again for it.
- **Tests.** The UI test libraries (`tools/ui-test-lib.sh`,
  `tools/ui-windows-lib.ps1`, `tools/ui-macos-lib.sh`) and the Python UI
  tests set `MITCAD_LANGUAGE=en`: the tests read English texts whatever the
  machine's language. `tools/ui-language-test.sh` (English, Finnish and
  the pseudo-language), `tools/ui-language-de-test.sh` and
  `tools/ui-language-ja-test.sh` on Linux (German for the longest captions,
  Japanese for a script with glyphs of its own), and
  `app.ui-windows-language` with `app.ui-windows-language-<code>` start
  MitCad in English, in the registered
  interface languages and in the pseudo-language. Each translated
  interface has its own macOS test, `app.ui-macos-language-<code>`, and
  every language its start test ([below](#the-start-test)); the commands
  are walked once, in English ([the command walk](#the-command-walk)).

## Adding a language

1. Start its file and its line in the list (German, `de`, as the example;
   a code such as `pt_BR` for a regional variant, as Brazilian Portuguese
   was added in mitcad#2652):

   ```bash
   cmake -DLUPDATE=<Qt>/bin/lupdate -DTOOL=<build>/tools/translations/mitcad-translations \
         -DWORK=<build>/translations-work -DADD_LANGUAGE=de -P tools/translations-update.cmake
   ```

   This writes `app/translations/mitcad_de.ts` and `model_de.ts` (the
   model's messages, [below](#the-models-messages)) with every text
   unfinished and the line `de <count>` in `languages.txt`.
2. Translate (below). The first message to translate is the language's own
   name: the context `LanguageName`, source `English`, translated as the
   language names itself (`Deutsch`). Preferences lists the language by it.
3. Add a column to the [glossary](#glossary), with the language's style
   (its form of address, its capitals), before the bulk of the
   translation, and keep to it: the terms of the CAD programs people use
   in the language, not word-for-word translations.
4. Name it where Finnish is named: the user guide's
   [Language](user-guide/preferences-and-diagnostics.md#language) section; Qt's own catalogue
   `qtbase_<code>.qm` (Qt names a regional one so: `qtbase_pt_BR.qm`) in
   the setup scripts (`tools/dev-env/setup-user.sh`, `setup-macos.sh`,
   `setup-windows.ps1`) and the package checks (`tools/appimage-test.sh`,
   `tools/check-bundle-macos.sh`, `tools/installer-windows-test.ps1`); a
   start in it (`tools/ui-scripts/language-<code>.mitcad-ui`), which
   `app.ui-windows-language-<code>` and `app.ui-macos-language-<code>` run
   once the language is in the list (Linux needs no test of its own for
   it); its catalogue in the unit tests (`app/tests/language.cpp`, and
   `app/tests/model_messages.cpp`, which checks that every model message
   template is translated). In a language script's
   `expect-ribbon-labels` a tab may be written `tr:<English name>`
   (`tr:Aircraft`): the catalogue's own word for it, so that a better
   translation does not break the test, and a missing one fails it
   (mitcad#7166). The Windows and macOS
   start tests take every language of the list by themselves, as does the
   [lookup check](#the-lookup-check), which checks its catalogue against
   every text the command walk looked up. A code with a region (`zh_CN`, `pt_BR`)
   is matched to what systems call it, also with a script (`zh-Hans-CN`;
   `codesFor` in `app/framework/Language.cpp`). A language in a script of
   its own needs a font with its glyphs. The Linux test environments install
   `fonts-noto-cjk` for Chinese and Japanese through `tools/dev-env/install-packages.sh`
   or `tools/dev-env/build-root.sh`. The unit tests' glyph checks
   (Japanese, Simplified Chinese, Ukrainian) ask the interface font with
   Qt's fallback to a font of the writing system, as the application
   does; where the tests' offscreen platform has no font of that writing
   system (on Windows it has no fonts at all: it reads Qt's own
   `lib/fonts`, which Qt no longer ships), the check is left out with a
   note (mitcad#2753).
5. Build: the catalogue is compiled, installed and listed in Preferences
   with no change of code. Check it with `--language de`, and the layouts
   with the pseudo-language (below).
6. The words that people search components by, `app/translations/search_<code>.ts`
   ([below](#words-of-the-component-search)), and the file's line in `CATALOGUES`
   (`core/vcs/src/library/own_words.rs`).
7. Optional, the learning content (mitcad#4011, Korean first): the user
   guide's translation `docs/user-guide.<code>.md` (`user-guide.ko.md`),
   which Help › User Guide opens in that language at the same version
   (`app/CMakeLists.txt` lists the files it finds at configure time,
   `framework/UserGuide.hpp`), with links into the English guide for what
   it does not cover (the English guide is one file per chapter,
   mitcad#5699: a link names the chapter's file and the section's anchor,
   `user-guide/sketches.md#constraints`, and `user-guide.md` alone is its
   start with the contents); and a lesson of the example tutorials repository in
   the language (`docs/examples/tutorials/tutorials/sketch-extrude-ko/`),
   its `language` the code, its page and its guide steps' texts translated,
   its log lines (`mitcad:tutorial:…`) English. Both use the glossary's
   terms and name the commands as the interface does. The guide's
   keyboard chapter is the language's Keyboard Shortcuts reference (the
   Keyboard and Mouse Overview, Keyboard Shortcuts and the default keys,
   as in `user-guide.ko.md`); the two windows themselves come from the
   catalogue. A UI test that types the language's own script into notes,
   title blocks, a revision and sketch texts in both layouts and prints
   the sheet, as `tools/ui-hangul-text-test.sh` does for Hangul, shows
   input, text fit and the printed page.

## Updating and translating

- **New texts.** After code adds or changes texts, refresh the files:
  `cmake --build <build> --target update_translations`
  (`tools/translations-update.cmake`: `lupdate` over `app/` without its
  tests and the paused AppKit frontend, its Objective-C++ files of the
  shared UI included (the macOS render client), `-no-obsolete`, no source
  locations, one run for all the languages, as it reads the sources once a
  run, then the new counts written into `languages.txt`). New texts
  come in unfinished and show in English until translated. How a new text
  is checked: `repo.translations` counts it unfinished in every language
  until it is translated ([the check](#the-check)); once the command walk
  reaches it, the walk adds its lookup to `app/translations/lookups.tsv`
  and fails until that list is committed (under check-all it passes and
  the check's row `translation-lookups list` says `written` instead,
  mitcad#3036), and `repo.translation-lookups`
  then fails on each language that does not translate it in the context it
  is looked up in ([the lookup check](#the-lookup-check)).
- **Translating.** Open the `.ts` file in Qt Linguist, or edit the XML: fill
  `<translation>` and remove `type="unfinished"` from an entry that is
  done. Only finished entries are compiled.
- **Keep:** placeholders (`%1`, `%L2`; `repo.translations` fails on a
  translation whose placeholders differ from the source's), the accelerator
  (one `&` before a letter when the source has one; `&&` is a literal
  ampersand), plural forms (a message with `%n` has the language's forms,
  `<numerusform>`; a form may say the number in words), units and their
  symbols (`mm`, `°`, `m³`), an example to type as it is typed (`40 in` is
  never the preposition nor the language's word for inch, `90 deg` never its
  word for degree, `0.00` never `0. 00`; `name = value` has the language's
  words for a name and a value, not for "value renames"; the unit test
  `translation_typed_units`, mitcad#6781, mitcad#6783, mitcad#6835), key names
  and shortcuts (`Ctrl+S`, `Esc`,
  `Tab`, `Enter`), product and format names (MitCad, STEP, DXF, 3MF), rich
  text tags (`<b>`, `<br>`) and file filters' patterns (`(*.stl *.obj)`).
- **Not translated:** log lines (`qDebug`, `qInfo`, the texts tests read),
  JSON keys and values of the API, command ids (`solid.extrude`),
  file-format keys, settings keys, file names, formulas, parameter names,
  names users give, the test driver's texts, and texts written with
  `QStringLiteral` for these reasons. A user-facing text found without
  `tr()` is wrapped in it. Names stored in a design are its data and keep
  the language they were made in: the default names of new items (Body1,
  Sketch1, Component1:1) and the names of materials and appearances, which
  the built-in library gives in English and a design keeps as it got them
  (mitcad#1674). The built-in materials' names are the exception
  (mitcad#1689): they are stored in English, in the design, its files,
  exports and the MCP results, and shown translated (the glossary's
  *built-in materials*), in the context `MaterialName`
  (`shownMaterialName` in `app/framework/Appearances.cpp`): in the
  material lists, the Material and Appearance tools' pickers, `Default
  (%1)`, the Browser's Material menu and Send to Slicer's material rows. A
  name the user gave, in the design or a library of the user's or the
  project's, is shown as it is, also when it reads as a built-in one's;
  appearances' names stay as stored.
- **Texts an agent reads** stay English in every language
  (`QStringLiteral`, mitcad#1471): the MCP tools' refusals, busy answers
  and errors (`MainWindowMcp.cpp`, `MainWindowMcpUi.cpp`, the path checks
  of `mcp/AgentFolders.cpp`, `mcp/LiveServer.cpp`) and the chat's deny
  reasons returned as tool results (`agent/ChatController.cpp`). A text an
  assistant's application may show to the user is translated: the refusal
  of a blocked assistant (`assistantRefusal`) and the listener's failure
  in the agent indicator's menu.
- **Words put into sentences.** A log line names a pick by its English id
  (`SelectionItem::kindName`: `face`, `edges`; the column names of the
  Parameters and Configurations logs likewise), a user-facing text by its
  translated word (`SelectionItem::kindText`, `countText` and
  `summarizeText`, the context `SelectionKind`: alone in the singular and
  plural, and after a count, where Finnish takes the partitive, `%1
  tahkoa`). A translation that puts such a word at the start of a sentence
  or needs its case rephrases around it ("Valittu %1 kuuluu…") rather than
  bracketing it. A list joined in code gets its conjunction from a whole
  translated text (`walls %1 and %2`), never a joined `" and "`.
- **A timber frame's members** (mitcad#7707) are the model's roles, shown
  after a count and in the line of spliced plates
  (`app/build/TimberFrameTexts.cpp`): a name of two words ("king stud") is a
  model message, one of one word (stud, joist, rafter, header, sill,
  blocking) is in the context `FrameMember`, since the list of the model's
  messages takes no text of one word. A new role of one word is added there.
  The name is in the singular; a language whose word needs another form
  after a count puts the count last (`%2: %1` for `%1 %2`). The words are
  those of the glossaries' rows *member (Build)*.
- **The orientation cube's faces** (context `ViewCube`, mitcad#4264) name
  the side of the object it shows (the back side, not 'return'), one short
  word where the language has one, in capitals. The cube draws every name
  in capitals whatever case the catalogue has (`viewCubeFaceName`,
  `app/view/ViewCubeLabel.hpp`); a wider name is drawn smaller to fit the
  face. Each language's glossary below lists its six faces.
- **The model's messages** (Rust, `core/`: refusals, errors, warnings,
  notes) are translated as they are shown: [below](#the-models-messages).
- **English plurals** (mitcad#1756). A text with a count is written once,
  `tr("%1: %n degree(s) of freedom", nullptr, dof)`; English has its own
  catalogue of those texts only, `app/translations/mitcad_en.ts` (listed in
  `languages.txt` as `en`, refreshed with `lupdate -pluralonly`), whose two
  forms the English interface shows: "1 degree of freedom", "17 degrees of
  freedom", a verb or pronoun after the count agreeing ("1 waiting message
  was not sent"). Every language asks it last, so a count another language
  has not translated yet is still good English. It is no language to
  choose (`availableLanguages` lists English once). A new `%n` text comes
  into `mitcad_en.ts` unfinished at the next `update_translations`;
  `repo.translations` then asks for its two forms, and refuses a form that
  keeps a bracketed plural ("face(s)") or an entry that is no plural. A
  count built outside `tr()`, `.arg(count)` after a "(s)", shows the
  brackets in every language: give it `%n` (`repo.ui-strings` refuses
  it, mitcad#1758; a text with two counts is made of parts, each with
  its own `%n`).

## The model's messages

The model (Rust, `core/`) writes its refusals of commands, the errors and
warnings of features, import notes, project and version errors and its
other texts for the user in English, and the JSON API, MCP and the command
line keep them English: agents and scripts read them. The application
translates what it shows the user, as it shows it (mitcad#1284).

- **Ids.** A message's id is its *template*: the English text of the Rust
  source with its values as `%1`, `%2`, ... (`format!("feature {uid} does
  not exist")` is `feature %1 does not exist`), as Qt names a text by its
  English source. `mitcad-translations messages` (`tools/translations`)
  finds them: every string literal of `core/`'s Rust sources with two words
  side by side, outside comments, test modules (`#[cfg(test)] mod`, test
  files and crates), the arguments of panics, assertions, `expect` and log
  macros, and the texts only agents and the command line read (`mcp`,
  `chat.rs`, `cli.rs`, `bin/`). They are listed in
  `app/framework/ModelMessageTemplates.cpp` (generated: 10090 templates
  when this was written), which lupdate reads into the context
  `ModelMessage` of each language's `app/translations/model_<code>.ts`. That
  file is compiled with `mitcad_<code>.ts` into one catalogue, is checked by
  `repo.translations` with it and counts in its baseline; it is apart only
  because one file would pass the size the repository takes (3 MB a
  file). `model_fi.ts` and `model_pt_BR.ts` are close to it: their
  translations are kept concise, and a language whose model catalogue
  would pass it needs that file split. The list is also where
  `repo.ui-strings` reads the messages' spelling (American, mitcad#7228): a
  finding there is mended in the Rust source. Where only the spelling of a
  message changes, its `<source>` is changed in every `model_<code>.ts` too,
  so that its translations stay.
- **On display.** `modelMessage` (`app/framework/ModelMessages.hpp`)
  matches a message to its template (the whole message; of several that
  match, the one with the most fixed text), takes its values, translates
  the template and puts the values back: names, numbers with units and
  references stay as they are, and a value that is a message of its own
  (`%1: %2`, `the geometry kernel does not support %1`) is translated in
  turn. A message that is no template is translated line by line and after
  a lead-in of the application's that ends in `: `. A template the
  catalogue has not translated, and a text of no template, stay English.
  English shows the model's texts untouched. Where it is applied: the
  status line and the message band, a command panel's message, the warning
  and error boxes, the browser's and the timeline's feature errors and
  notices, the Sketch Palette's solve notices (linked or not), its warnings
  (also acknowledged) and a failed solve's reason, the 3D Sketch Palette's
  failed solve and warnings, the sketch tools' notes and warnings each
  translated before they are joined into one notice (mitcad#5922;
  `app/sketch/PaletteTexts.hpp`: the palette compares and logs the English,
  its `Sketch Palette solve:` and `Sketch Palette warnings:` lines stay
  English), and wherever the application keeps a model's text to show it:
  a refusal caught from a command or query (`modelMessage(e.what())`), the
  host's `lastError()` as a dialog or panel shows it, and the `error`,
  `warning`, `reason`, `problem` and `note` texts and `warnings` of the
  model's answers (imports, exports, versions, projects and live updates,
  libraries, configurations and tables, drawings, BUILD and the machine
  elements). The texts the application matches against the model's English
  (the print library's known refusals, the binding warnings' prefixes, a
  linked component's refusal) are matched first and translated after. A
  log line written where only the English is at hand keeps it; one written
  from the shown text shows the language.
- **Cleaned forms** (mitcad#1635). A message that names topology, a body's
  uid or an internal id is shown without them (mitcad#1327, #1612;
  `plain_message` and `FeatureError::from_text` in
  `core/model-base/src/notice.rs`): `line c4 does not exist` is shown as
  `a line does not exist`, `body F2.b0 (from Extrude1) belongs to …` as `a
  body (from Extrude1) belongs to …`. So `mitcad-translations messages`
  lists beside each template its cleaned form, made as that cleaner makes
  it: a value after the word of a kind (`line c%1`, `body %1`, a list
  `faces %1 and %2`) is taken out with the word kept and "a" or "an"
  before a single one unless its noun phrase has a word like "the", "its"
  or a possessive (mitcad#1638: `the driven dimension %1` is shown as `the
  driven dimension`, `the result's face %1` as `the result's face`); without
  one the article goes before the phrase's modifiers (`meets boundary curve
  %1`: `meets a boundary curve`, `Bend edge %1`: `A bend edge`), or before
  the word of the kind after a word a verb follows (`does not fit face %1`:
  `does not fit a face`). An id elsewhere (`c%1`, `p%1`) becomes its kind
  ("a curve", "points"); a value followed by ` mm` is a length and stays.
  A value whose format argument names a kind of topology (`{face}`,
  `{vertex}`, `{seed_edge}`) where no word of a kind is before it is listed
  with that kind put in as the cleaner shows such a name (`plane {face}: …`
  gives `plane a face: …`, mitcad#1638), so it is translated whole and
  not as `plane %1` with English words in its value; a positional `{}` does
  not say its kind, so such a message names its argument when it can hold
  a topological name (mitcad#1650). A value that is a list of such names
  is named so on purpose, `<kind>_names` (`{region_names}`,
  `{split_face_names}`: `split into {region_names}` gives `split into
  regions`); a plural alone (`{edges} edges`) is a count and stays a value,
  as does a value followed by its own kind's word. One that may be a name of
  any kind, a face, an edge or a vertex (a projection's source), is named
  `{topo}` or `*_topo` and listed once with each kind (`the projection of
  {topo} …` gives `the projection of a face …`, `… an edge …`, `… a
  vertex …`). The values left are numbered again (`a body (from %1)
  belongs to %2`). The cleaned forms are
  translated as whole messages like any other template; some of them are
  never shown (a value after such a word that is no name, a line number),
  and their translations only keep the list complete. The cleaner's test
  `cleaned_templates_are_listed` checks that the list has every cleaned
  form the cleaner itself makes.
- **New and changed messages.** The two lists,
  `ModelMessageTemplates.cpp` and `ModelMessagePluralTemplates.h`, are not
  edited by hand. Kudeflux makes them for each snapshot from that
  snapshot's own `core/`, so a message is listed exactly where its code is
  in, also when an unfinished ticket's code is left out (W-694); the copy
  of them that it shows can be older. In a build tree of your own the ctest
  `repo.model-messages` fails after a message of `core/` was added or
  changed, until the lists are written again:
  `cmake --build <build> --target update_translations` writes them
  (`mitcad-translations messages <source root> --write`) and then the `.ts`
  files, where the new templates come in unfinished. Either way a new
  message still has to be translated, as any other text. It keeps its
  translation as long as its template's text stays the same.
- **Translating them.** As the interface's texts (above). Keep every `%N`
  and never give one a case ending: a value is a name, a number or another
  message, so a translation puts a noun before it ("piirrettä %1", "arvo
  %1") or a colon after it. A template that is a fragment put after another
  text (" and along their sides") stays a fragment with its leading space.
  A template whose value is an English word ending (`%1 occurrence%2`)
  cannot be translated well; such messages are worded in `core/` without
  it as they are touched. The same holds for a value that is an English
  word or phrase of no template of its own (`the curve is a %1, not a line`
  with `spline`, `along the %1` with `x axis`, `a curve ends %1` with
  `at`) and for a message joined of pieces (`format!("{}{said}", …)`),
  which matches only a general template such as `%1 is not %2`: `core/`
  writes one whole message per case, with only names, numbers and
  messages of their own as values (`format!("{what} is not a plane")`,
  one literal per curve kind; mitcad#1626). A command word is no value
  either: each command refuses in its own whole message, chosen by the
  caller (`%1 is not mounted by Mount Component: there is no mount to
  dissolve` and `… to remove`, not `… to %2`; so do the Build tab's
  warnings for a start or an end, a screw or a nail, a width or a height;
  mitcad#4616; and a joinery cut's size, a joint its members do not take and
  the undo step of joining them, which name the joint in words, `half-lap`
  and not the API's `half_lap`; mitcad#7920). The same holds for the word of
  a size, a direction or a mode: the CAM checks name a router bit's diameter or radius, a pattern's
  first or second direction, a corner's radius or chamfer, roughing or
  finishing, a lathe code, a post's missing command and the mode a turning
  program is in (`a tool change in polar coordinate interpolation`) each in
  a whole message, chosen by the caller (an enum or one literal per case),
  and a sketch refuses an entity of the wrong kind without the kind's
  name as a value (`k3: c4 is not a line or an arc`, not `is a %1,
  expected %2`; mitcad#4798). The name of an expression function
  (“switch”, “choose”) is a name as written and stays a value. A lead-in of one word and a
  value (`format!("section {}: {e}", …)`) is no template of its own (a
  template has two words side by side), so it would stay English before a
  translated rest; where such a message is common, its lead-in is part of
  each whole message (`section %1: an edge found again after a change in
  %2`, a loft's renamed references; mitcad#1688). A count is no `%n`
  here: the template cannot give the catalogues a count, so a count
  before a bracketed plural (`{n} key(s) of the new scan`) would show the
  brackets in every language. `core/` writes one whole message for one
  and for several (`a key of the new scan was not shown`, `{n} keys of
  the new scan were not shown`; zero gets its own where it is shown) or
  puts the count after a colon (`files written: {}`), and `mitcad-translations
  messages` (`repo.model-messages`) refuses a template with a count before
  a word with "(s)", "(es)" or "(ies)", up to two words between and none
  of them a determiner or a word that ends a noun phrase (mitcad#1759).
- **Plural templates** (mitcad#3005). A message whose count stands before
  its noun ("3 constraints lost their geometry …") names that format
  argument `plural_count` in `core/` (`let plural_count = lost;` then
  `format!("{plural_count} constraints lost their geometry …")`), beside
  its own message for one ("a constraint lost its geometry …"), since
  English has two forms. `mitcad-translations messages` lists such a
  template in `ModelMessageTemplates.cpp` as any other (the count a
  numbered value: `%1; %2 edges the file no longer has left out`), and
  its plural form in a list of its own,
  `app/framework/ModelMessagePluralTemplates.h`: the count as `%n`, the
  other values numbered without it (`%1; %n edges the file no longer has
  left out`), each a `QT_TRANSLATE_N_NOOP`, so lupdate makes it a plural
  entry of `model_<code>.ts`: each language gives its forms (Polish
  three: `%n krawędź`, `%n krawędzie`, `%n krawędzi`). The main list
  stays as an earlier build of the tool writes it, so a refresh with one
  changes neither list. Both are translated (the numbered one with the
  count after a colon or in brackets). `modelMessage` matches the plural
  form, not the numbered one (whose first value would take a lead-in
  with the count, "Hole1: 12", rather than leave it to `%1: %2`): its
  count matched as a number, the catalogue's form asked for it
  (`QCoreApplication::translate` with the count) and the other values put
  back. A template has one count at most; a
  message with two counts is made of parts or puts one after a colon. A
  list (`{files}`) is no count: its message for one and for several are
  two whole messages, with no word ("is", "are", "it", "them") put in as a
  value.
- **Counts of several kinds** (mitcad#3077). Counts of different kinds
  are not joined into one value ("not imported: 2 point clouds, 1 text"):
  each kind is a warning or a line of its own, a whole message for one
  and a plural template for several (`not imported: 1 text`, `not
  imported: {plural_count} point clouds`; the mesh tools' information
  `Removed 2 triangles from the mesh`, `Filled 1 hole in the mesh`; a
  sketch's redundant items `Redundant: 2 constraints follow from the
  others`). Where one message has more counts than its one plural count,
  the others follow a colon or stand in brackets (`Smoothed 1200 vertices
  (passes: 5); …`, `Found 3 regions of the mesh; planes: 1, cylinders: 1,
  free-form: 0`), as the version history's summary for a person does for
  all of its (`features added: 1`, shown part by part in the language by
  the Version History window). No helper puts a noun with an English
  plural ending or an article and a kind's word into a message (the
  `.3dm` import names an object `the object "Bracket" on the layer
  Parts`, whole templates; an annotation's refusal says `this kind of
  annotation …`; an equation curve's and a datum's refusals are one
  message per kind).
- **No word of a kind as a value** (mitcad#3148). A message about one of
  several things of a tool is one whole message for each (Combine's `the
  target mesh`, `the tool mesh`, `tool mesh 2`; Plane Cut's piece `above`
  and `below`; Offset's side; a fitted surface's kind; a mesh tool's
  refusal of a body that is no mesh, one per tool), and a mesh's openings
  are counts after a colon (`(holes: 2, open edges: 24, edges of more
  than two triangles: 0)`). A range that is a value has a dash and no word
  (`2–3 mm`, not `2 to 3 mm`: a Trace's shortened fades). A piece a message used to end with (`,
  trimmed where …`, `; the surface lies …`) is a line of its own. A
  sketch's own redundant item is one whole message for its kind of
  constraint or dimension (`Redundant: the Coincident follows from the
  others`; the entities it is on painted), what it follows from in words
  only in the agents' text (the detail). The Version History window shows
  the whole comparison in the language part by part
  (`app/files/VersionComparison.cpp`): its structure and the diff's fixed
  words are the application's texts (the context `VersionComparison`),
  every other part a model message (a sketch's counts are whole messages:
  `sketch entities added: 3`), names, numbers and values as they are.
  The sketch's other conflict texts likewise (mitcad#3159,
  `core/sketch/src/conflict.rs`): a sketch that does not solve counts its
  items (`conflicting constraints: 3 constraints and dimensions can't all
  hold with projected geometry`, a plural template), an edit refused for a
  conflict is one whole message for each kind of change (`the fillet
  can't hold with other constraints of the sketch (in conflict: 1)`, `the
  new dimension can't hold with fixed geometry`; no change's words put in
  as a value), and a partly redundant item one for its kind (`the
  Symmetry partly repeats the others; it still removes one degree of
  freedom`); the items named in words only in the detail. So is an edit
  the others imply in full (mitcad#3303, `conflict::implied`: `the new
  constraint would over-constrain the sketch: it takes no freedom away,
  the others already fix all it constrains`), and the application's
  Replace notices say the blocking item's kind in a whole message of their
  own (`… it can't hold with another dimension of the sketch.`, `Dimension
  added; it replaced a constraint that blocked it.`,
  `app/sketch/SketchConflict.cpp`), not the model's words for it.
- **Tests.** `test_app`'s model message tests check the matching, the
  values, plural templates (each matched by its message for several and
  given its forms in every catalogue, mitcad#3077) and English fallback
  and verify every template in Finnish, Italian,
  Simplified Chinese, Brazilian Portuguese, Spanish, German, French, Polish and the pseudo-language. The pseudo-language marks the
  model's messages too (every template of the two generated lists, with or
  without an entry in the languages' files), so a model message left English shows without
  brackets; `MITCAD_LOG_UNTRANSLATED=1` logs each shown text that stayed
  English (`Untranslated model message: <text>`), but not a text the
  application composed of its own translations, which is in the language
  already: a command's name and its prompt ("Deixar pender: selecione
  item."), a translated hint with its key filled in (mitcad#2753,
  `interfaceComposed` in `app/framework/Language.cpp`). The language UI
  tests show the model's refusal of a feature that does not exist in
  English, Finnish, Italian, Simplified Chinese, Brazilian Portuguese,
  Spanish, German, French, Polish and the pseudo-language.
- **The geometry's words** (mitcad#5729). A refusal the geometry (C++,
  `geometry/src`) words and a feature passes on unchanged is no template
  by itself: the list is made from `core/`'s Rust sources only. Without
  one it is matched after its first colon only, where a shorter template
  may take the rest, and the person reads one message in two languages
  ("the faces cannot be moved: el cuerpo …"). Such refusals that a feature
  commonly shows are listed whole in `core/`, beside the feature that
  passes them on, with a test that the geometry still says each of them:
  Offset Face's in `GEOMETRY_REFUSALS` (`core/model/src/features/
  offset_face.rs`; also Move Face's and Offset Face's refusal of a face
  carried past a smooth edge, worded in `geometry/src/carried_past.hpp`,
  mitcad#6048), and the Fillet's refusal of a rounding wider than
  the face beside its edge in `GEOMETRY_REFUSALS` of
  `core/model/src/features/fillet.rs` (mitcad#5921), and Revolve's of a
  profile or face that reaches past the axis in `GEOMETRY_REFUSALS` of
  `core/model/src/features/revolve.rs` (mitcad#6110), the size a
  placeholder (`{}`) as in a Rust message. The same holds for
  a note the geometry adds to a shape it built (`Shape::add_note`), which
  the feature shows as its warning (mitcad#6141: a general template, `%1 is
  not %2`, took the Shell's note about a rounding apart and showed it half
  in English, saying the opposite). A new or changed note is listed in
  `GEOMETRY_NOTES` beside the feature that passes it on (`shell.rs`,
  `fillet.rs`, `chamfer.rs`, `rib.rs`, `flex.rs`), one whole message for
  each role, corner type or end and for one and several faces
  (`{plural_count}`); the tests
  in `core/model/src/features/geometry_notes_tests.rs` put the notes
  together from the string literals of the C++ and compare them with the
  list (mitcad#6130). What the
  check of a fillet's or a chamfer's result finds (`dressup_check.cpp`) is
  one to three sentences in one note, each with a count of the other
  places: `DRESSUP_FINDINGS` in `fillet.rs` lists how they are put
  together (`{first}. {second}. Check the result.`, `{finding} (and on
  {plural_count} more faces)`), each finding a message of its own,
  translated in turn. What the geometry tells without warning, a feature's
  information (`Shape::add_info`) and what its panel points out while it is
  open (`Shape::add_remark`), is listed the same way in `GEOMETRY_INFOS` of
  `fillet.rs` and `chamfer.rs` (mitcad#6153), a text the geometry puts names
  in with a value for them (`the faces {names} lie on one surface …`): the
  list has its form without the names beside it. `test_app` matches the
  notes, the information and the remarks to their templates and reads them
  in every language.
- **General templates** (mitcad#6130). A template with one or two words of
  its own (`%1 is not %2`) fits many sentences that are not its own. It is
  not taken where one of its values has a `; ` in it, so is made of clauses,
  and is no message of its own: the message stays English, and
  `MITCAD_LOG_UNTRANSLATED=1` logs it. A template without words (`%1: %2`)
  puts none in and is taken as before.
- **Warnings of sizes** (mitcad#7742). A thread that does not fit its face
  is one whole message for each case (`ThreadFit` in
  `core/model/src/features/thread.rs`): a hole or a shaft, too large or too
  small, with or without what to change by hand, a custom thread's with its
  word (`custom %1 (Ø%2) on a face …`). The values are the designation, the
  lengths and the reason, a message of its own. With "larger", "minor" and
  "the hole's" as values and the manual clause joined on after a `; `, the
  whole warning stayed English. So are a plastic rule's warnings about a
  boss's wall, a snap fit's arm and a rest's wall, and a joinery cut that
  does not meet its component, leaves nothing of it or fails, one for each
  kind of cut with the cut named in words (`the half-lap cut …`, `cut_misses`
  and the two after it in `derived_part.rs`; mitcad#7900). The reason that a
  feature gives its face no dimension names the feature by its name alone
  (`the face was made by %1, not from a dimension`, `fit_source` in
  `thread/fit.rs`): a type's or a kind's identifier (`offset_face`,
  `half_lap`) is in none of these, neither in the English text nor as
  a value. A panel that puts a capital, a full stop or words of
  its own round a model message translates the message first (`fitText` in
  `app/commands/HoleCommands.cpp`): changed, it matches no template.

## Words of the component search

A search for components (Insert from Library, the component picker, `library_search` with a `language`)
takes the words of the interface's language beside English ones (mitcad#7930): *mutteri* finds nuts, *Sechskantmutter
M8* the hexagon nuts with a size M8. The components' names stay in English. The words are data:

- **The things.** `app/translations/search_en.ts` lists the things that people search for, 192 of them:
  the parts, their kinds and their materials. `<source>` is the thing, `<translation>` the English
  words that are searched for, a comma between them: `hexagon, hex`. They come from the names, the
  keywords and the groups of the parts library and of MitCad Cloud's libraries, the most frequent first. Each
  component there has at least one of them (29.12.2026: the 781 of the parts library 2.13.0, the 22
  of the Community library).
- **A language's words.** `app/translations/search_<code>.ts` gives each thing the words that the trade uses, the most
  usual first: `<source>screw</source>` has *ruuvi*, `<source>bolt</source>` *pultti* and *ruuvi*. A word may be in
  several entries: it then finds all of them. A word may be several words (*roue dentée*).
- **Two entries in brackets** are no things. `(small-words)` are left out of a search: *vis à bois*. `(joining-letters)`
  stand between the parts of a compound (German *s, es, n, en*); only a language that writes its words together
  has them.

These are Qt Linguist files like the others, but MitCad reads them itself: they are built into the
search (`core/vcs/src/library/own_words.rs`), so a changed file needs a build.

**What is found by itself**, and needs no entry:

- the beginning of a word, from three letters on (one Chinese character, two of Japanese or Korean);
- another ending: a plural, a case, a gender (up to four letters more, two fewer); give a plural only when
  its stem changes (*wąż*, *węże*);
- a compound whose parts have entries (*Kugelhahn*, 六角ナット); give one when its parts say something else
  (*hammashihna*);
- a word without its accents, and with *ae*, *oe*, *ue* for the German letters; hiragana for katakana.

**To add or correct a word**, edit the `<translation>` of its thing. Write it in lower case and in the form of a
dictionary. **To add a thing**, add it to `search_en.ts` where its frequency puts it and to every
`search_<code>.ts`. An English word of the libraries that is another word in a language (the French
*coin*, a corner) goes into `(other-words)` of `search_en.ts`: an English search then finds first what it finds in every
language, and what the language's word means after that.

**The check.** `repo.translations` ([The check](#the-check)) reads the file of every language of `languages.txt`
and names each thing that it lacks, an entry without words, an empty word between two commas, a word that is
there twice and an entry that is no thing. The tests of the search are `core.vcs.library`
(`core/vcs/src/tests/library/own_words_7930.rs`).

A fresh reader checked the words of each language for wrong trade words in mitcad#7930, without a native speaker for
most of them. Irish and Maltese are the least certain: corrections are welcome.

## Translations a merge dropped

A merge that conflicts in a catalogue and keeps one side whole drops every
text the other side had changed. Merging the branch again brings nothing, as
it is an ancestor by then. `tools/translations/restore-texts.py` (mitcad#7720;
git and Python only) puts them back:

```bash
python3 -I tools/translations/restore-texts.py <worktree> <tip> <base> [--write] [--list]
```

- `<tip>` is the branch's tip, `<base>` its merge base with the target before
  the merge: `git merge-base <merge>^1 <tip>`, where `<merge>` is the commit
  that merged it.
- It compares the two and the work tree by context, source and comment. A
  finished translation the branch changed, and that the work tree still has as
  at the merge base, gets the branch's text. A text changed since stays as it
  is, and so does a message the branch added.
- Without `--write` it only counts, and exits with 1 when texts are lost: run
  it so after each merge of a branch that changed translations. `--list`
  prints the texts, also those changed since.
- When a restored text was unfinished in the work tree, the baselines are
  written anew (`mitcad-translations baseline app/translations/languages.txt`).
- The ctest `repo.translation-restore-self-test` runs it on planted
  catalogues.

## The check

The ctest `repo.translations` (`tools/translations`, `check`) reads every
language of `languages.txt`: its `.ts` file is there and every
`mitcad_*.ts` is listed; no obsolete or vanished entries; each finished
translation keeps its source's placeholders and accelerator, splits no number
of the source with a space (`0. 01` for `0.01`) and has no ordinary space
between a quotation mark and a placeholder (`“ %1 ”`; French writes no-break
spaces inside its quotes, `«&#xa0;%1&#xa0;»`; mitcad#6785), and keeps the
patterns of a file filter in their brackets (`(*.stl *.obj)`, `(*)`); no
Turkish text has "NGC", "NED" or "(İngilizce)", which a machine translation
left in many, where its source has no such word (mitcad#7874); and its count
of unfinished entries is its baseline. A count above the baseline fails
(new texts came in without the refresh writing the count); a count below
it fails too and names the lower baseline to write: the baseline only goes
down as the language is completed, to 0. `repo.translations-self-test`
checks the scanner on planted catalogues.

## The lookup check

A text is found only in the context the code looks it up in at run time,
which is not always the one `lupdate` filed it under: a label marked in
`QObject` and looked up in `Choice` is missing from every catalogue at once,
so the catalogues agree with each other and a comparison between them does
not see it (mitcad#2755). So the [command walk](#the-command-walk) records
every lookup MitCad makes and one check compares every catalogue with that
record, whatever languages the walks walk.

- **The record.** With `MITCAD_RECORD_LOOKUPS=<file>`, MitCad writes each
  translation lookup it makes, once, to that file (`LookupRecorder` in
  `app/framework/Language.cpp`, installed after every catalogue so that it
  is asked first; it gives no translation, so the interface is as without
  it): the context, the source text, the disambiguation and whether the
  language's catalogue has it in that context (`found`), only in its
  context-free copy (`without-context`) or not at all (`missing`); `-` in
  English, which loads no catalogue but its plural forms. Tabs, line ends
  and backslashes in a field are written `\t`, `\n`, `\r` and `\\`. It
  records in any language; the command walk runs in English.
- **The list.** The walks write the record, sorted, beside their log as
  `lookups.tsv`: on Linux `<log>.lookups.tsv` (and
  `ui-command-walk.lookups.tsv` in check-all's log folder; each of the
  walk's parts under check-all `ui-command-walk-<part>.lookups.tsv`
  there), on Windows and macOS in the test's output folder. The whole
  Linux walk (`tools/ui-command-walk.sh`) also refreshes the list
  kept in the repository, `app/translations/lookups.tsv`
  (`tools/translations/check-lookups.py --refresh`): the lookups it made, and
  the listed ones it did not reach whose text the catalogues still have (a
  text removed from the code leaves the list with it). It fails when the
  list changed, with the list written: when it looked up a text the list
  did not have (naming it), or a listed text is gone from the catalogues (a
  text taken out, or a list a walk of another tree wrote); the change that
  altered the texts commits the list. Under `tools/check-all.sh` a changed
  list does not fail the walk (mitcad#3036): the refresh exits 3 for a list
  it changed and wrote (1 for an error, which still fails), the walk hands
  its lines over in `check-logs/ui-command-walk.lookups-changed`
  (in `MITCAD_UI_LOG_DIR`, the log folder check-all gives every UI test, so
  also a check-all pinned from before this rule lets it pass), and
  check-all names the written list in a row of its own,
  `translation-lookups list` with the result `written` (it
  passes, as the walk's run again did before), printing the new lookups and
  "commit it with the change". The walk so runs once in a check: before, it
  failed, ran again after the other UI tests and passed then only because
  its first run had written the list, and the test runner took that for a
  failure under load and lowered its room. Under check-all the walk runs in
  parts (mitcad#4802, [the command walk](#the-command-walk)), which only
  write their lists: once every part has passed in the UI step, check-all
  refreshes the list from all of them together (`walk_lookups`), with the
  same row; when a part did not run or failed, it leaves the list as it
  was and says so. The list holds only the lookups the check reads
  (below).
- **The check.** The ctest `repo.translation-lookups`
  (`tools/translations/check-lookups.py`, run with `python3 -I`, seconds, no
  build and no walk) reads the list and every catalogue of `languages.txt`
  (`mitcad_<code>.ts`, not `en`) and fails on each looked-up text that a
  catalogue does not translate (a finished entry) in that very context,
  with the same disambiguation, naming the languages, the context and the
  text, and saying where the catalogues have it instead when they have it
  in another context. It also fails on each lookup the walk found only
  without its context. It does not read the lookups in Qt's own contexts
  (Qt's catalogue of the language translates them; the list of the
  start test, below, and the few others Qt asks for: a tab's close button, file,
  image and socket errors), the model's messages (context `ModelMessage`,
  [below](#the-models-messages)) or texts without a letter. It fails when
  the list holds no lookup. A listed lookup whose text no catalogue has in
  any context and no source of `app/` or `core/` writes (a text of a branch
  the tree does not have, or one taken out of the code) is stale: it is
  named in a note, not counted, and the walk's next refresh drops it; a
  text the sources do write and no catalogue has (marked nowhere) fails.
  A text counts as written only as a whole string literal, between its
  quotes: met in a comment (a doc comment that quotes an old tooltip) or
  inside a longer literal, it does not keep a stale lookup failing
  (mitcad#3978). A text the sources write only as pieces of several
  literals is not found there and counts as stale. The tests' sources
  (`app/tests`, each crate's `tests/`, `core/model-tests`,
  `core/model-testkit`) are not read: a text only a test writes is never
  looked up. The check reads the
  sources once, when the first such text is asked about, and keeps the
  pieces of each file between two quotes as a set (mitcad#6038): a text
  without a quote and a line end is written when it is one of them, and
  only a text with a quote or a line end (a raw literal's) is searched for
  in the sources joined. Searching all 140 MB of the sources twice for
  each stale lookup (about 50 of them) was most of the check's time once
  the catalogues were parsed side by side (mitcad#5990). The source files
  are read side by side as well (mitcad#7683): on a cluster node that has
  not read the tree yet, each file waits for the network. Read one after
  the other, the check took 39 and 49 s there for 8 s of computing.
  `repo.translation-lookups-self-test` checks it
  on planted catalogues: a text missing in one language, a text marked in
  another context only, another disambiguation, a lookup found without its
  context, a stale lookup, and the refresh.
- **A new language** is checked by this check alone: its catalogue is read
  as soon as its line is in `languages.txt`, against every text the walk
  looked up.
- **A failure** is fixed in the catalogues or the code, not in the list: a
  text missing in one language is translated there; a text the catalogues
  have only in another context is marked for `lupdate` in the context it
  is looked up in (`QT_TRANSLATE_NOOP("<context>", "…")`, or its call names
  that context) and translated; a text for logs or agents is taken out of
  `tr()`. The walk reaches what an empty design with a body, a sketch and a
  drawing shows: the panels of a feature being edited, the dialogs a
  command opens only on a pick and the texts of errors are not in the
  list; the unit test `choice_label_catalogues` covers every fixed choice's
  label.

## The context check

The lookup check and the language start tests see a text looked up in a
context other than the one `lupdate` filed it under only after the
catalogues are refreshed, at the merge (mitcad#5342: a file's own `tr()`
helper looked its texts up in `MovementLevels`, `lupdate` filed them under
`mitcad` and `mitcad::MovementLevels`, and every language start test of
the bundle failed). `tools/translations/check-contexts.py` sees it in the
sources, in seconds, without a build:

```sh
python3 -I tools/translations/check-contexts.py <worktree> [--base origin/dev] [--lupdate <Qt>/bin/lupdate]
```

- **The files.** The C++ files the branch changed since its merge base
  with the base (uncommitted and untracked ones too) that `lupdate` reads
  (`tools/translations-update.cmake`: `app/` without its tests and the
  paused AppKit frontend), and the `.cpp` beside each changed header.
  `--files` names files, `--all` takes every file `lupdate` reads.
- **Where lupdate files a text.** It runs Qt's `lupdate` on just those
  files, as the refresh does (`-I app`), into `build/check-contexts/`
  (`--work`); `lupdate` is found by `--lupdate`, `MITCAD_LUPDATE`,
  `LUPDATE`, `PATH` or a build tree's `CMakeCache.txt` under `build/`.
- **Where it is looked up.** A small scanner reads the same files and the
  project headers they include and follows C++'s name lookup of `tr()`: a
  lambda named `tr` in the function, the class (`Q_OBJECT`: its name with
  its namespaces and outer classes; `Q_DECLARE_TR_FUNCTIONS(X)`: X as
  written; neither: its base class's `tr()`, a Qt base's name such as
  `QDialog`), then the enclosing namespaces' own `tr()` helpers and the
  context they pass on. `X::tr()` is class X's, a struct declared in the
  function too (`lupdate` files those under the struct's name);
  `QCoreApplication::translate("<context>", …)` is its context as written.
  A text whose run-time context it cannot tell (a base class it does not
  find) is counted and skipped, never reported.
- **It fails** (exit 1) on each text looked up in another context than
  `lupdate` files it under (`file:line`, both contexts and the text), and
  on each literal context looked up at run time
  (`translate("<context>", <not a literal>)`,
  `Q_DECLARE_TR_FUNCTIONS(<context>)`) that no catalogue has, `lupdate`
  files nothing of the changed files under and that is not Qt's own
  (`Q<Name>`) or the model's messages: it can never find a translation.
  Exit 2 when `lupdate` is not found or `git` or `lupdate` fails.
- **A failure** is fixed in the code: the text is looked up in the context
  `lupdate` gives it, or filed under the one it is looked up in
  ([Contexts](#how-it-works): a struct with `Q_DECLARE_TR_FUNCTIONS` at
  namespace scope, a call that names its context, a class's own
  `Q_DECLARE_TR_FUNCTIONS` with its namespaces, a helper with its
  namespace's context).
- **Its test.** The ctest `repo.translation-contexts` runs
  `check-contexts.py --self-test` with the build's `lupdate` on the planted
  sources of `tools/translations/context-fixtures/` (read as C++, never
  compiled): each finding is the one a comment `// expect: mismatch <run
  time> | <lupdate>` or `// expect: unknown <context>` plants on its line,
  and no other. A whole-tree run (`--all`) checked 24495 texts in 1911
  files without a finding when it came in.

## The pseudo-language

A test build (`BUILD_TESTING`) also makes `mitcad_xx.qm`
(`tools/translations`): the application's texts from the first language's
`mitcad_<code>.ts` (`pseudo`), the model's messages from their generated
lists `app/framework/ModelMessageTemplates.cpp` and
`ModelMessagePluralTemplates.h` (`pseudo-messages`). So a new model message
is in it as soon as the lists have it, before any `model_<code>.ts` does. It
has every text as its source with accented letters, a third longer and in
brackets (`Extrude` → `[Éxtrúdé ··]`), placeholders, accelerators, markup and a
trailing ellipsis or colon kept. A size written in a text keeps its unit
(`25 mm`, `1 in`), as it does in every language: it is what the user types
(mitcad#6811). It is never installed. Start MitCad with
`--language xx`: a text without brackets did not go through a catalogue (a
text without `tr()`, or one built from pieces), a cut label or a fixed
width shows where a longer language would not fit. `MITCAD_LOG_UNTRANSLATED=1`
logs each text no catalogue translated (`Untranslated: <context>: <text>`)
and each text found only through the context-free copy
(`Fallback: <context>: <text>`: its context at run time is not the one
`lupdate` recorded), in any language. The language smoke tests check the
pseudo-language's ribbon captions, Box panel, Appearances dialog and
language choice in Preferences. On macOS, `app.ui-macos-language-xx` runs
these checks in the Floating and Docked layouts.

The same layout checks run for a language whose smoke-test script has
them (`language-es.mitcad-ui`, `language-fr.mitcad-ui`): its Box panel,
an Extrude choice, the Appearances dialog and Preferences' language
choice and note, besides the tabs' captions. On Linux, a language's
test (German's and Japanese's, `ui_language_floating` of
`tools/ui-language-lib.sh`) runs such a script, marked by a line
`# Layouts: Docked and Floating`, once more in the Floating layout with
the toolbar's labels under the icons, where longer captions have the
least room (mitcad#2779). A script that checks only what the language's
texts decide (the tabs' captions, the command search, the language choice
and a model message) is marked `# Layouts: Floating` (mitcad#5990; Italian,
Japanese and Ukrainian since mitcad#6038, whose scripts check their texts
in an Extrude choice, a hint and a message as well, none of them a
layout's room): the test starts MitCad once, in the Floating layout with
the labels under the icons (the default layout, where the captions have
the least room), in place of one start in each layout. A script that names
no layout (English, Finnish, Brazilian Portuguese, Simplified Chinese)
runs once, in the Docked layout the UI tests start in; Brazilian
Portuguese's checks there that its Box panel, Extrude choice and the
toolbar's labels under the icons fit the Docked layout's room. Pictures for a review of a language's layout:
`tools/ui-language-look.sh <code> <dir>` saves, on the hidden display and
in both layouts, the window with its ribbon, the Box panel, the
Appearances dialog, Preferences and its open language list. What those
pictures would show cut, a script checks with the test step
`expect-texts-whole` (mitcad#2851): every visible label, button, check
box and closed drop-down's chosen entry of the focused dialog, or of the
command panel (`expect-texts-whole commandPanel`), as wide as its text
needs (a wrapped label as high), naming each cut text; the toolbar's
labels have their own check. `language-de.mitcad-ui` runs it on the Box
and Extrude panels, the Appearances dialog and Preferences.

## The start test

The languages are not walked command by command (mitcad#2793; a walk of
every command took about 400 s a language, an hour of UI test time for all
of them). Their texts are checked without a run: a text at a translation
call is found by `lupdate` and counted by [the check](#the-check) in every
language alike, and a fixed choice's label by `repo.choice-labels` and the
unit test `choice_label_catalogues` ([Fixed choices](#how-it-works)). What
needs a running MitCad, its start in the language, its menus and Qt's own
catalogue, is the start test's, and every command opened and closed is
[the command walk](#the-command-walk)'s, once, in English.

On Linux the start checks are made in German, Japanese and Finnish: the
first start of `tools/ui-language-de-test.sh`, `tools/ui-language-ja-test.sh`
and `tools/ui-language-test.sh` makes them before the language's own steps
(mitcad#6038). The other languages take the same path with another
catalogue, which [the check](#the-check) reads without a run. The start
tests of their own of mitcad#2793, one more start for each language, are
removed (mitcad#6092). `app.ui-windows-language-<code>` on Windows
(Finnish's in `app.ui-windows-language`) and `app.ui-macos-language-<code>`
on macOS make them in the same way, before the language's own steps in its
one start. All three use the shared driver script. The Windows test runs in
the layouts the language's `# Layouts:` line names, as the Linux one.

`ui_language_start_run` (`tools/ui-language-lib.sh`, which each Linux
language test calls through `ui_language_part`) starts MitCad with
`--language <code>` and `MITCAD_LOG_UNTRANSLATED=1` and runs
`tools/ui-scripts/language-start.mitcad-ui` and then the language's own
script (`language-<code>.mitcad-ui`), put together in one script; it
checks the application's log up to the language's own first step, as the
start test of its own checked the whole of its run's. The start's
script: every menu of the window
filled as when it opens (`walk-menus`: the menu bar's, the ribbon's and
the panels' drop-downs), then Qt's own file dialog (Import) opened, its
File name field found, and closed again. On Linux the steps begin once the
test's shell has given the main window the keyboard (`ui_language_run`):
given while the dialog is open, it takes the keyboard from the dialog, and
the command search opened next closes at once. The test fails when MitCad did not
start in the language, on each `Untranslated:` or `Fallback:` line of a
text of MitCad's the menus show, naming the menu; Qt's own texts that
Qt's catalogue lacks (its key names) are left out, but not the labels of
Qt's file dialog (Look in, Files of type, File name), which the Qt
catalogues for Finnish, Brazilian Portuguese, Spanish, Italian,
Simplified Chinese, Ukrainian, German, French and Polish provide.
MitCad supplies any missing mnemonic forms in their original Qt context.
The setup scripts and package checks cover each language's Qt catalogue.
The start-up logs whether it loaded Qt's catalogue
(`Language: Qt's catalogue qtbase_<code>.qm loaded`, or `not loaded` and
why), and the start test fails with that cause when it did not
(mitcad#2753). The lines `Untranslated: QGuiApplication: QT_LAYOUT_DIRECTION`
(asked while the catalogues are installed, before Qt's) and
`Untranslated: QProgressBar: %p%` are Qt's own and appear in every
language; `Untranslated model message:` lines are not counted. On
Windows the start test also writes the lines it counts to
`untranslated.txt` in its output folder. A text it reports is marked for
`lupdate` in its context and translated (above), or, a text for logs or
agents, taken out of `tr()`. A bundle of an integration branch (one other
than `dev` and `main`) carries untranslated texts until its merge into
`dev`, where they are translated once: its check sets
`MITCAD_UNTRANSLATED_ALLOWED=1`, and the start tests then report MitCad's
`Untranslated:` and `Fallback:` lines (a text found only without its
context) as notes instead of failing on them, and the Choice label
catalogue test its untranslated labels; Qt's catalogue and the labels of
Qt's file dialog fail as before (mitcad#1335).

## The command walk

The command walk is a command smoke test, not a language test: it runs
once, in English, without the log of untranslated texts. On Linux it is
`tools/ui-command-walk.sh` (the whole walk, run by hand; it refreshes the
lookup list), and under check-all five UI tests, its parts
`tools/ui-command-walk-<part>-test.sh` (mitcad#4802: in one piece it grew
to 500 s and more, and with each command): `menus` (the menus and the
Browser's context menus), `model` (the solid, surface and construction
commands), `view` (the view, inspection and selection commands and the
view's toggles), `other` (every other command) and `sketch` (the sketch's
and a drawing's commands). Each starts MitCad of its own and runs the
sections of the walk script that name it (`# part:` lines; "all": the
start's checks and the design every part walks on;
`tools/ui-command-walk-lib.sh`), with its own time limit (its `# check-all
time limit:` line, from its share of the walk's known-good time). Each
part fails when the script's parts and the parts' tests disagree, so no
section is left out, and the `other` part walks every command the others
do not. On Windows it is four tests,
`app.ui-windows-command-walk-<part>`: `model`, `view` (with the `menus`
part), `sketch` and `other`; each fails when the script names a part none
of them walks. On macOS it is `app.ui-macos-command-walk`, the whole walk.
All of them run
`tools/ui-scripts/command-walk.mitcad-ui` (the test steps of
`app/framework/TestDriverWalk.cpp`): every menu filled as when it opens
(`walk-menus`), the context menu of each row of the Browser and the other
visible lists (`walk-context-menus`), every command opened as its button
would and closed again, its dialogs and windows closed and its panel
cancelled (`walk-commands`), then the sketch's commands in a sketch and a
drawing's in a drawing. What a command shows is closed 60 ms after it
opened, once the model does not compute; a command that has only logged a
line has until the log is quiet, and one that does nothing 400 ms
(`app/framework/WalkSettle.hpp`, mitcad#7042); a last look after the walk
closes what came later. A slow walk step's line names the commands that took
the longest. It fails on a command that crashes MitCad, leaves
something open or cannot be closed, and when the steps do not reach their
end. A command that leaves the sketch (Finish Sketch, Cancel Sketch) is
left out of the sketch's walk: once the sketch is gone, every later
command would wait for it until its time runs out, so `walk-commands`
fails at the first command that leaves the sketch and names it
(mitcad#2261). The walk reaches what an empty design with a body, a sketch
and a drawing shows; the panels of a feature being edited, the dialogs a
command opens only on a pick and the texts of errors are not walked.

The command walk also records the lookups of the
[lookup check](#the-lookup-check) (mitcad#2755): it runs with
`MITCAD_RECORD_LOOKUPS` and fails, too, when it recorded no lookup. Each
walk writes its lookups beside its log; the whole Linux walk refreshes
`app/translations/lookups.tsv` and fails when that list changed, the list
written to be committed. Under check-all the parts hand their lists over
and check-all refreshes the list from all of them once every part has
passed, naming a written list in a row of its own (mitcad#3036,
mitcad#4802, [the lookup check](#the-lookup-check)).

## Contributions

The `.ts` files are plain Qt Linguist files: a translation platform that
reads them (Weblate, for example) can be connected to the repository later
without a change of the application (mitcad#1284, item 5). The glossary
below is the reference for its translators too.

The Polish interface was contributed by GitHub user cyryllo
(mitcad/Mitcad#583: the catalogues `mitcad_pl.ts` and `model_pl.ts`, the
Polish glossary and its style), offered to be taken over, and taken over
and completed for MitCad in mitcad#3005: the texts that came after it
translated by its glossary and terms, and the model's messages that took
English words as values ("has" or "have", "was" or "were", a plural "s")
written as whole messages, a count among them as a plural template
([below](#the-models-messages)).

The Hungarian interface began with the catalogues and glossary contributed
by GitHub user FeaXR in mitcad/Mitcad#805, based on MitCad 0.76.0.

The Vietnamese interface was contributed by GitHub user phambc in
mitcad/Mitcad#1725 (the catalogues `mitcad_vi.ts`, `model_vi.ts` and
`qt_dialogs_vi.ts`, a glossary of 247 terms and the drafts of its UI
tests), based on MitCad 0.91.0 and made with the help of machine
translation. In mitcad#5655 the 6414 texts that came after it were
translated by its glossary, its short names were read through once for the
word of the trade and the case of their letters, and its texts on gears,
router bits, welds, sheet-metal shapes, drafts, nesting and tool cribs, and
those that name a command, were translated anew where they said something
else, all of it with machine help. No native speaker has reviewed the
result yet, and the longer messages are the least even part.

## Glossary

One term per concept; a column per language. Finnish follows established
Finnish CAD and engineering usage.

Finnish style (mitcad#1475): a "Click to …" text (and "Double-click to",
"Press … to", "Drag … to", "Hold … to") says the result first and the
action as *-malla*, not with *-kseen* or *-ksesi*: "Click the first point
to close" is "sulje napsauttamalla ensimmäistä pistettä". What *napsauta*
clicks is in the partitive: "napsauta keskipistettä", "napsauta toista
päätä", never "napsauta keskipiste".

| English | Finnish (fi) | Note |
|---|---|---|
| design | malli | the document; a new design: uusi malli |
| project | projekti | |
| Cloud project, Local project | pilviprojekti, paikallinen projekti | |
| version | versio | record a version: kirjata versio; Version History: Versiohistoria |
| repository | repositorio | remote: etärepositorio |
| sync | synkronoida | Sync: Synkronoi; a sync: synkronointi |
| edit lock | muokkauslukko | read-only: vain luku |
| live updates | reaaliaikapäivitykset | broker: välityspalvelin |
| component | komponentti | |
| occurrence | esiintymä | |
| body | kappale | solid body: solidi; surface body: pintakappale; mesh body: verkkokappale |
| mesh | verkko | never verkkomalli (malli is a design); Convert Mesh: Muunna verkko; Save as Mesh: Tallenna verkkona |
| feature | piirre | |
| sketch | luonnos | Create Sketch: Luo luonnos; Finish Sketch: Lopeta luonnos |
| through the bodies (drawn) | kappaleiden läpi | Sketches Through Bodies: Luonnokset kappaleiden läpi; Selection Through Bodies: Valinta kappaleiden läpi; Show All Sketches, Hide All Sketches: Näytä kaikki luonnokset, Piilota kaikki luonnokset |
| 3D sketch | 3D-luonnos | Create 3D Sketch: Luo 3D-luonnos; Convert to 3D Sketch: Muunna 3D-luonnokseksi; 3D Sketch Palette: 3D-luonnospaletti; route (a 3D sketch's path): reitti |
| text (sketch) | teksti | anchor (a text's): ankkuri; Position X, Y: Sijainti X, Y; a text on a path: polulla oleva teksti; QR code: QR-koodi |
| Flex (the tool and what it lays) | Flex | the item: taipuisa osa (osa after the first mention); node: solmu; end of a pipe: putken pää; twist: kierto; bend radius on edge: taivutussäde syrjän yli; flat side: lape; hose: letku; wire: johdin; strip: nauha |
| relation (3D sketch) | suhde | a 3D sketch's constraint; Relations: Suhteet; In plane: Tasossa; in-plane relation, Fix, dimension: tasosuhde, tasokiinnitys, tasomitta; Align X: Suuntaa X; Keep Axis, Keep Plane: Pidä akselilla, Pidä tasossa |
| On Sketch Plane | Luonnostasolla | the relation; Release from Plane: Vapauta tasosta; Release Plane: Vapauta taso |
| attach, detach (3D sketch) | linkittää, irrottaa | Attach: Linkitä; Detach: Irrota; linked reference: linkitetty viittaus; source: lähde; Replace Reference: Korvaa viittaus; reference curve: viitekäyrä; On Face (a point on a face): Tahkolla |
| handle (3D sketch) | kahva | tangent handle: tangenttikahva; anchor: ankkuri; Pick Normal: Poimi normaali; seen edge-on: näkyy syrjittäin |
| wall (grown from sketch curves) | seinämä | thin walls, ribs, webs; sketch plane: luonnostaso; Thin Extrude: Ohut pursotus |
| profile | profiili | |
| curve | käyrä | |
| line | viiva | |
| arc | kaari | |
| circle | ympyrä | |
| rectangle | suorakulmio | |
| slot | ura | |
| spline | splini | |
| point | piste | |
| vertex | kärkipiste | |
| edge | särmä | |
| face | tahko | a body's face |
| surface | pinta | the surface of a face; Surface group: Pinta |
| plane | taso | construction plane: aputaso |
| axis | akseli | construction axis: apuakseli |
| construction geometry | apugeometria | Construct group: Apugeometria |
| constraint | rajoite | |
| dimension | mitta | Sketch Dimension: Luonnosmitta |
| parameter | parametri | user parameter: käyttäjäparametri |
| configuration | konfiguraatio | option: vaihtoehto; row: rivi; rule: sääntö; binding: sidonta (a configuration's only; input bindings are näppäinmääritykset) |
| table | taulukko | key column: avainsarake; parameter column: parametrisarake |
| extrude | pursotus (pursottaa) | |
| revolve | pyöräytys (pyöräyttää) | |
| sweep | pyyhkäisy | |
| loft | siirtymäpiirre | |
| fillet | pyöristys (pyöristää) | |
| chamfer | viiste (viistää) | |
| shell | kuorinta | |
| draft | päästö | taper angle: päästökulma |
| hole | reikä | clearance hole: välysreikä; tapped: kierteitetty; press fit: puristussovite |
| Normal (a hole's fit, between Fine and Coarse) | Keskikarkea | ISO 273's medium series, beside Hieno and Karkea; never *Normaali*, the label of the Normal direction (mitcad#5197) |
| thread | kierre | |
| pattern | kuvio | rectangular: suorakulmainen kuvio; circular: ympyräkuvio |
| mirror | peilaus | |
| offset | siirtymä | Offset Face: Siirrä tahkoa |
| split | jako (jakaa) | |
| combine | yhdistä | join: liitä; cut: leikkaa |
| assembly | kokoonpano | Assemble group: Kokoonpano |
| joint | liitos | |
| ground, unground (an occurrence) | kiinnittää, vapauttaa kiinnitys | Ground: Kiinnitä; Unground: Vapauta kiinnitys; grounded: kiinnitetty; never maadoittaa (electrical earthing); the render environment's ground: maa |
| flexible (an occurrence, a subassembly) | joustava | Flexible: Joustava; its own joints move in its parent; rigid there: jäykkä |
| sheet metal | ohutlevy | flat pattern: levitys; bend: taivutus |
| drawing | piirustus | |
| view (a drawing's) | kuvanto | base view: peruskuvanto; Flat Pattern View: levityskuvanto (mitcad#2446); projected: projektiokuvanto; section: leikkauskuvanto; detail: detaljikuvanto; break: katkaisu; parent view: emokuvanto; the 3D view: näkymä |
| orientation cube | suuntakuutio | its faces, in capitals: ETU, TAKA, VASEN, OIKEA, YLÄ, ALA (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| standard view | näkymä + direction | Front View: Näkymä edestä; Back View: Näkymä takaa; Left View, Right View: Näkymä vasemmalta, Näkymä oikealta; Top View, Bottom View: Näkymä ylhäältä, Näkymä alhaalta; Isometric View: Isometrinen näkymä; each a whole text, never a name put into "%1 View" (mitcad#1687) |
| sheet (a drawing's) | arkki | template: pohja; title block: nimiö; scale: mittakaava; first/third angle: ensimmäinen/kolmas kulma |
| drawing symbols | symbolit | balloon: osanumero; center mark: keskiömerkki; centerline: keskiviiva; datum label: perustemerkki; feature control frame: toleranssikehys; surface finish: pinnanlaatu; hatching: viivoitus; hole table: reikätaulukko |
| drawing dimensions | mitoitus | ordinate: koordinaattimitoitus; baseline: rinnakkaismitoitus; chain: ketjumitoitus; aligned: suuntainen |
| annotation | merkintä | |
| note | huomautus | |
| geometric tolerance | geometrinen toleranssi | straightness: suoruus; flatness: tasomaisuus; circularity: ympyrämäisyys; cylindricity: lieriömäisyys; profile of a line, of a surface: viivan muoto, pinnan muoto; parallelism: yhdensuuntaisuus; perpendicularity: kohtisuoruus; angularity: kaltevuus; concentricity: samankeskisyys; runout: heitto; datum: peruste; fit: sovite; deviation: poikkeama; leader: viiteviiva; characteristic (GD&T): toleranssityyppi |
| comment | kommentti | open: avoin; addressed (by an agent): käsitelty; resolved: ratkaistu; resolution: ratkaisu; retarget: siirtää; pin: nasta |
| bill of materials | osaluettelo | |
| cut list | leikkuuluettelo | cut sheet: leikkuuarkki |
| stock (cut list) | aihio | stock length: aihion pituus; offcut: hukkapala; kerf: sahausrako; running meters: juoksumetrit; grade (timber): lujuusluokka; finish: pintakäsittely; part number: osanumero |
| opening (Build) | aukko | sill: alareuna; partition: väliseinä; rough opening: karkea aukko; top plate, bottom plate: yläjuoksu, alajuoksu |
| material | materiaali | classes: Metal: metalli; Resin: hartsi; Wood: puu |
| material properties | materiaaliominaisuudet | material dataset: materiaaliaineisto; Young's modulus: kimmokerroin; Poisson's ratio: Poissonin luku; yield strength: myötöraja; a material's variant: muunnelma |
| built-in materials (their names) | sisäänrakennetut materiaalit | Steel: Teräs; Stainless Steel: Ruostumaton teräs; Cast Iron: Valurauta; Aluminum: Alumiini; Copper: Kupari; Brass: Messinki; Titanium: Titaani; ABS Plastic: ABS-muovi; PLA Plastic: PLA-muovi; Nylon: Nailon; Polycarbonate: Polykarbonaatti; Glass: Lasi; Water: Vesi; Resin - Standard: Hartsi - vakio; the base library's PA (Nylon): PA (nailon); ABS, ASA, PETG, PLA and TPU as they are; shown translated, stored in English (mitcad#1689) |
| appearance | ulkoasu | |
| texture | tekstuuri | base color: perusväri; roughness: karheus; opacity: peittävyys; emission: hehku |
| property set | ominaisuusjoukko | property type: ominaisuustyyppi |
| design policy | mallin käytäntö | violation: rikkomus; sketch attachment: luonnosten kiinnitys |
| timeline | aikajana | |
| Browser | Selain | the panel |
| Preferences | Asetukset | |
| command | komento | |
| command panel | komentopaneeli | float the panel: irrota paneeli; dock it: telakoi paneeli |
| AI assistant | tekoälyavustaja | AI Assistants (Preferences page): Tekoälyavustajat |
| agent | agentti | custom agent: oma agentti; custom command: oma komento |
| chat, conversation | keskustelu | New Conversation: Uusi keskustelu; chat history: keskusteluhistoria |
| model (an AI's) | kielimalli | never malli, which is a design |
| sign in | kirjautua | sign-in: kirjautuminen; signed in: kirjautunut |
| API key | API-avain | |
| configuration (an assistant's) | määritys | a design's configuration: konfiguraatio |
| extension (an assistant's) | laajennus | |
| listener | kuuntelija | MitCad's listener for assistants |
| cache | välimuisti | memory cache: muistivälimuisti; disk cache: levyvälimuisti |
| formula | kaava | Formula Editor: Kaavaeditori; formula template: kaavapohja (malli is a design) |
| expression | lauseke | |
| parent (component) | yläkomponentti | |
| body transfer | kappalesiirto | |
| hybrid assembly | hybridikokoonpano | |
| snap | kohdistaa | snapped: kohdistettu |
| preview | esikatselu | |
| pick | poimia | |
| select | valita | selection: valinta |
| navigation | navigointi | pan: panorointi; orbit: kierto; zoom: zoomaus; left, middle, right drag: vasen veto, keskiveto, oikea veto; middle button: keskipainike; trackpad: ohjauslevy; snapshot: tilannekuva |
| input bindings | näppäinmääritykset | navigation bindings: navigoinnin näppäinmääritykset; modifier keys: muokkausnäppäimet; a configuration's binding: sidonta |
| typed (a value) | syötetty | a typed value: syötetty arvo; the verb stays: type the radius: kirjoita säde |
| exit code, exit status | paluukoodi | |
| web viewer (a project's) | verkkokatselin | Update Web Viewer: Päivitä verkkokatselin |
| layer (DXF, DWG, 3D print) | kerros | never taso, which is a plane; layer height: kerroskorkeus |
| view cube, orientation cube | suuntakuutio | its faces: ETU, TAKA, VASEN, OIKEA, YLÄ, ALA |
| root component | pääkomponentti | the root's default name, Root: Juuri |
| render environment | renderöintiympäristö | light: valo; point, spot, area light: pistevalo, kohdevalo, pintavalo; sun: aurinko; ground: maa; exposure: valotus; samples: näytteet; denoise: kohinanpoisto; scene: kohtaus; render worker: renderöintiprosessi |
| motion study | liiketutkimus | key: avainkohta; step: askel |
| update | päivitys | release: julkaisu; pre-release: esijulkaisu; release notes: julkaisutiedot; channel: kanava |
| report (to the developers) | raportti | feedback: palaute; bug report: virheraportti; the report kinds Bug, Tweak, Feature: Virhe, Muutos, Uusi toiminto; issue form: ilmoituslomake; debug log: vianetsintäloki |
| render | renderöidä | |
| print (3D) | 3D-tulostus | slicer: viipaloija; print bed: tulostusalusta |
| printer, process (3D print) | tulostin, prosessi | plate: alusta; print value: tulostusarvo; nozzle: suutin; filament: filamentti; purge volumes: huuhtelutilavuudet |
| preset (a slicer's) | esiasetus | filament preset: filamenttiasetus; variant: muunnelma; built-in: sisäänrakennettu; My library: Oma kirjasto |
| print (paper) | tulostaa | page: sivu; fit to page: sovita sivulle; portrait/landscape: pysty/vaaka |
| tolerance | toleranssi | |
| export | viedä | Export…: Vie…; import: tuoda |
| stored bodies | tallennetut kappaleet | an imported file's; base feature: peruspiirre; replay: toistaa |
| recover | palauttaa | autosave: automaattinen tallennus; discard: hylätä |
| library | kirjasto | library component: kirjastokomponentti; supplier: toimittaja |
| Start, Solid, Build, Make | Aloitus, Solidi, Rakenna, Valmistus | the tabs |
| 3D Print, Laser, CNC | 3D-tulostus, Laser, CNC | the Make workspace's tabs; its groups Slice: Viipalointi, Printers: Tulostimet, Prepare: Valmistele, Setup: Kiinnitys, 2D Milling: 2D-jyrsintä, 3D Milling: 3D-jyrsintä, Turning: Sorvaus, Toolpath: Työstörata |
| Create, Modify, Inspect, Insert, Select | Luo, Muokkaa, Tarkastele, Lisää, Valitse | the groups |
| Auto | Auto | an input's automatic value: Auto (%1) |
| Cancel | Peruuta | every Cancel button, Qt's own dialogs too (Qt's catalogue says Peru) |
| member (Build) | rakenneosa | timber: puutavara; stud: pylväs; plate: juoksu; joist: palkki; rafter: kattokannattaja; header: ylityspalkki; trimmer: pielipylväs |
| connector | liitin | junction: liitoskohta |
| fastener | kiinnike | wood screw: puuruuvi; nail: naula; set screw: pidätysruuvi |
| miter | jiiri | butt: puskuliitos |
| frame (coordinates) | kehys | mount frame: kiinnityskehys |
| joint motion | kierto, liuku | Turn Z: Kierto Z; Slide Z: Liuku Z; rest: lepoarvo |
| driver, follower | käyttävä, seuraaja | |
| Machine Elements | Koneenosat | the Create menu's group of gears, pulleys and bearings; plainer than koneenelimet (mitcad#1687) |
| gear | hammaspyörä | module: moduuli; pressure angle: ryntökulma; mesh (gears): ryntö; backlash: hammasvälys; profile shift: profiilinsiirto |
| pulley | hihnapyörä | belt: hihna; travel: liikevara |
| bearing | laakeri | rolling element: vierintäelin |
| bore, hub, keyway | akselireikä, napa, kiilaura | |
| mortise and tenon | kolo ja tappi | the command: Tappiliitos |
| equal spacing | tasajako | |
| rail | kisko | guide rail: ohjauskisko |
| section (loft) | poikkileikkaus | |
| relief (sheet metal) | vapautusleikkaus | bend relief: taivutuksen vapautusleikkaus |
| hem | reunataitos | |
| K-factor | K-kerroin | |
| stitch, unstitch | ompele, pura ompelu | |
| patch | paikkaus | |
| thicken | paksunna | |
| boss, rib (plastic) | torni, ripa | |
| Anaglyph 3D | Anaglyfi-3D | stereo depth: stereosyvyys; convergence: konvergenssi |
| suppressed (a feature) | vaimennettu | |
| pattern instance | kopio | not esiintymä, an occurrence |
| helix, coil | kierukka | |
| replay (an import's history) | toisto | translated (an imported item): muunnettu; not translated: ei muunneta; decoded: purettu |
| counterbore, countersink, counterdrill | lieriöupotus, kartioupotus, porausupotus | |
| heat-set insert | lämpöupotettava kierreholkki | its hole: holkin reikä |
| nut pocket | mutteritasku | width across flats: avainväli |
| print bridging (of a hole) | tulostussiltaus | bridged: siltattu |
| stair run, riser, tread | syöksy, nousu, askelma | landing: tasanne |
| prime tower (3D print) | esitäyttötorni | brim: reunus; skirt: helma; raft: lautta; ironing: silitys; retraction: takaisinveto |
| key names | Shift, Ctrl, Alt, Enter | as on the keyboard, never translated (not Vaihto) |
| navigation bar, toolbar | navigointipalkki, työkalurivi | Pin to Navigation Bar: Kiinnitä navigointipalkkiin; Unpin from Navigation Bar: Irrota navigointipalkista; Pin to Toolbar: Kiinnitä työkaluriville |
| node, twist (a flexible item laid through the model) | solmu, kierto | Delete Node: Poista solmu; Set Twist: Aseta kierto; Reset Twist: Nollaa kierto; tightest bend: jyrkin taivutus; to route: reitittää; an end (of a pipe or an item): pää |
| gravity, let hang, keep shape (a hanging cable) | painovoima, anna roikkua, pidä muoto | Let It Hang: Anna roikkua (its panel's Gravity: Painovoima; Direction From: Suunta kohteesta; Clear Gravity: Poista painovoima; Damping: Vaimennus; Ends: Päät; Start Pinned: Alku kiinnitetty; End Pinned: Loppu kiinnitetty); keep the shape: pidä muoto; pinned: kiinnitetty (pin: kiinnitä); let go (a node): vapauta; hangs free: roikkuu vapaana; settle, rest: asettua, levossa; pulled tight: kireällä; fixed length: kiinteä pituus; slack: löysä |
| setup (CAM) | kiinnitys | New Setup: Uusi kiinnitys; never asetus, which is a setting |
| operation (CAM) | työstövaihe | Facing: Tasaus; Contour: Ääriviiva; Pocket: Tasku; Drill: Poraus; Adaptive Clearing: Mukautuva rouhinta; Rest Machining: Jäännöstyöstö; contour (the operation) in a sentence: ääriviivatyöstö |
| toolpath | työstörata | Generate: Laske; Simulate: Simuloi; Post Process…: Jälkikäsittele…; the program: ohjelma |
| stock (CAM) | aihio | stock body: aihiokappale; margin: vara; stock to leave: jätettävä työvara |
| work zero, work offset | nollapiste, työkoordinaatisto | probe the work zero: mittaa nollapiste anturilla; G54–G59 as they are |
| machine (CNC) | kone | controller: ohjain; travel: liikealue; tool changer: työkalunvaihtaja; router: jyrsinkone; rapid: pikaliike; machine library: konekirjasto |
| tool (CAM) | työkalu | flat end mill: varsijyrsin; ball end mill: pallopääjyrsin; bull nose end mill: nurkkapyöristetty varsijyrsin; drill: pora; chamfer mill: viistejyrsin; engraving cutter: kaiverrusterä; cutter: terä; tool library: työkalukirjasto |
| flute length | leikkuupituus | flutes: terät; stick-out: ulkonema; corner radius: nurkkasäde; point angle: kärkikulma; shank: varsi; holder: pidin; collet: kiristysholkki; collet nut: kiristysmutteri |
| spindle | kara | spindle speed: karan nopeus; coolant: jäähdytys; flood: tulvajäähdytys; mist: sumu; air blast: ilmapuhallus |
| feed | syöttö | plunge feed: pistosyöttö; feeds and speeds: syötöt ja nopeudet; climb, conventional: myötäjyrsintä, vastajyrsintä |
| heights, depths (CAM) | korkeudet, syvyydet | clearance height: siirtokorkeus; retract height: vetäytymiskorkeus; safe height: turvakorkeus; step down: askelsyvyys; stepover: sivuaskel |
| entry (CAM) | sisääntulo | plunge: pisto; ramp: ramppi; helix: heliksi (a helix curve is kierukka); lead in and out: sisään- ja ulosajokaaret; engagement: kosketuskulma |
| holding tab | pidike | peck drilling: askelporaus; canned cycle: ohjaimen porauskierto |
| acknowledge (a warning) | kuitata | Acknowledge Warning: Kuittaa varoitus; Acknowledge All Warnings: Kuittaa kaikki varoitukset; acknowledged: kuitattu; Show Again: Näytä uudelleen (mitcad#1935) |
| toolbar labels | työkalurivin tekstit | Icons only: Vain kuvakkeet; Labels under icons: Tekstit kuvakkeiden alla; the buttons' short labels (the context `RibbonLabel`): Sketch: Luonnos; Section: Leikkaus |
| Fill Hole, Bridge (Form) | Täytä aukko, Silta | an opening of the cage: aukko; quads: nelikulmiot; segments: segmentit; whole openings: kokonaiset aukot (mitcad#1941) |
| shared miter | yhteinen jiiri | Miter Shared (the choice): jiirin valinta Jaettu; the component an end meets: kohdattava komponentti; Meets end %1 of %2: Kohtaa kohteen %2 pään %1; Leans: Kallistus (mitcad#1940) |
| rip (sheet metal) | repäisy (repäistä) | Rip Edges: Repäisysärmät; Bend Edges: Taivutussärmät; corner gap: nurkan rako; Convert to Sheet Metal: Muunna ohutlevyksi (mitcad#1949) |
| layout (toolbars and menus) | asettelu | default layout: oletusasettelu; Restore Default Layout: Palauta oletusasettelu; Move to Group: Siirrä ryhmään; Also Show in Group: Näytä myös ryhmässä (mitcad#1951) |
| along sketch lines (Build) | luonnoksen viivoja pitkin | Chain: Ketju; Place along sketch lines: Sijoita luonnoksen viivoja pitkin; edge frame: särmäkehys; left square: jätetään suoriksi (mitcad#1965) |
| second direction (sketch pattern) | toinen suunta | Direction 2: Suunta 2; At Right Angles: Kohtisuoraan; As Stored: Tallennettu (mitcad#1969) |
| Manage (the tab), other new tabs and groups | Hallinta | Parameters: Parametrit; Configurations: Konfiguraatiot; Rules: Säännöt; Design: Malli; Curves: Käyrät; Joinery: Puuliitokset; Project / Intersect: Projisoi / leikkaa (mitcad#4055); Customize Toolbar…: Mukauta työkaluriviä…; Reset Toolbar: Palauta työkalurivi; Recompute All: Laske kaikki uudelleen (mitcad#1975) |
| sheet process | levyprosessi | Metal: Metalli; Board: Kartonki (cardboard, corrugated board, fluted plastic sheet: kartonki, aaltopahvi, kennomuovilevy; folding carton: taivekartonki; corrugated polypropylene: PP-kennolevy); Laser Sheet: Laserlevy; plate (laser-cut): levy |
| bend allowance, bend deduction | taivutuslisä, taivutusvähennys | Allowance (how the flat length is worked out): Levityslaskenta; per 90°: 90°:lle |
| crease (board) | nuutti | to crease: nuutata; creasing, crease line: nuuttaus, nuuttausviiva; Crease Table: Nuuttaustaulukko; Crease Deduction: Nuutin vähennys; flute (corrugated board): aalto, aaltotyyppi; along/across the flutes: aaltojen suuntaisesti/poikki; blank: aihio |
| kerf (laser) | leikkausrako | kerf bend (living hinge): viiltotaivutus (elävä sarana); Living Hinge (the command, mitcad#7214): Elävä sarana; slit: viilto; Slit Lattice: Viiltokuvio; Row Pitch: Rivijako |
| finger joint | sormiliitos | finger: sormi; End Margin: Päätyvara; T-nut slot: T-mutteriura; Mating Plate: Vastinlevy; Flat Pack: Tasopakkaus |
| glue flap | liimaläppä | Taper: Kavennus; End Inset: Päädyn sisennys; Standard Box: Vakiolaatikko |
| die line | stanssikuva | Export Die Line…: Vie stanssikuva…; cut and crease lines: leikkaus- ja nuuttausviivat; engrave: kaiverrus; score: urotus; nest (parts on a sheet): sijoitella |
| block (sketch) | lohko | block instance: lohkon ilmentymä (not esiintymä, an occurrence; not kopio, a pattern instance); base point: peruspiste; Create Block: Luo lohko; Insert Block: Lisää lohko; Explode Block: Pura lohko; Edit Block: Muokkaa lohkoa; Finish Block: Lopeta lohko; Cancel Block: Peruuta lohko; Sketch Blocks: Luonnoslohkot |
| Break, Split at Point, Blend Curve (sketch) | Pilko, Jaa pisteessä, Liitoskäyrä | Trim stays Katkaise; break (the drawing view's) stays katkaisu |
| Extend to Meet (sketch) | Jatka kohtaamaan | Extend stays Jatka; not Liitä, which is the body Join (mitcad#2178) |
| simulation study | simulointitutkimus | Simulate (the tab): Simulointi; study: tutkimus; New Study: Uusi tutkimus; static analysis: staattinen analyysi; load case: kuormitustapaus (mitcad#2630) |
| support (simulation) | tuki | Supports: Tuet; Fixed: Kiinteä; Frictionless: Kitkaton; Pin: Tappituki; Displacement: Siirtymä; held: tuettu; prescribe (a displacement): määrätä |
| load (simulation) | kuorma | Loads: Kuormat; Force: Voima; Pressure: Paine; Moment: Momentti; Remote Load: Etäkuorma; Bearing Load: Laakerikuorma; Gravity: Painovoima; loaded: kuormitettu |
| meshing (simulation) | verkotus (verkottaa) | Mesh Settings: Verkotusasetukset; element: elementti; Element Size: Elementin koko; Growth Rate: Kasvusuhde; mesher: verkottaja; node: solmu |
| cell (a flow study's) | solu | Cell size: Solun koko; never koppi, which only those in the field know; the same word as a table's and Cell Grid's cell |
| solve (simulation) | ratkaista | Solve: Ratkaise (the group: Ratkaisu); a solve: ratkaisu; Cancel Solve: Peruuta ratkaisu; solver: ratkaisija; stiffness: jäykkyys; degrees of freedom: vapausasteet |
| results (simulation) | tulokset | stress: jännitys; Von Mises stress: Von Mises -jännitys; principal stress: pääjännitys; displacement: siirtymä (as an offset; the context tells them apart); deformation: muodonmuutos; Undeformed: Ilman muodonmuutosta; Exaggerated: Liioiteltu; safety factor: varmuuskerroin; strain: venymä |
| MitCad Cloud | MitCad Cloud | the product name, inflected: MitCad Cloudin, MitCad Cloudiin, MitCad Cloudissa, MitCad Cloudista; in compounds MitCad Cloud -projekti, MitCad Cloud -kopio, MitCad Cloud -kirjautuminen; state (its stored state): MitCad Cloud -tilatiedot (mitcad#1957) |
| sign out | kirjautua ulos | Sign Out of MitCad Cloud: Kirjaudu ulos MitCad Cloudista; signed out: kirjauduttu ulos; Sign in Again: Kirjaudu uudelleen; keychain: avainnippu; web browser: verkkoselain (Selain is the panel) |
| upload (to MitCad Cloud) | lähettää, lähetys | a save waiting to upload: tallennus (%n saves wait: %n tallennusta odottaa); Retry Uploads Now: Yritä lähetyksiä nyt uudelleen; Get Newer Versions: Hae uudemmat versiot; storage: tallennustila; offline: ei yhteyttä |
| space (MitCad Cloud) | tila | Spaces: Tilat; My projects: Omat projektit; Shared with you: Jaettu kanssasi; organization: organisaatio; admin: ylläpitäjä; owner: omistaja |
| working copy | työkopio | |
| rights, access (MitCad Cloud) | oikeudet, käyttöoikeus | Rights…: Oikeudet…; Who Has Access: Kenellä on käyttöoikeus; Remove Access: Poista käyttöoikeus; roles: Viewer: Katselija; Reader: Lukija; Commenter: Kommentoija; Editor: Muokkaaja; Manager: Hallinnoija; Ask to Edit: Pyydä muokkausoikeutta; Take Over Editing…: Ota muokkaus itsellesi… |
| licence, license | lisenssi | public project: julkinen projekti; gallery: galleria; share alike: jakaa samoin ehdoin; open hardware: avoin laitteisto |
| live events (MitCad Cloud) | reaaliaikatapahtumat | blob: tietolohko; hash: tiiviste |
| Sheet Parts (the tab) | Levyosat | the tab of sheet metal, board and laser-cut sheet (mitcad#2602, the Sheet Metal tab before); sheet metal itself stays ohutlevy, Convert to Sheet Metal stays Muunna ohutlevyksi |

### Drop Test in every language

The Simulate workspace's tab, study type and panel Drop Test (mitcad#7011), as
the language tests' lists of tabs expect them
(`tools/ui-scripts/language-<code>.mitcad-ui`). A language that takes a better
word changes it here and in its script.

| Language | Drop Test |
|---|---|
| bg | Тест на падане |
| cs | Pádová zkouška |
| da | Faldtest |
| de | Falltest |
| el | Δοκιμή πτώσης |
| es | Prueba de caída |
| et | Kukkumiskatse |
| fi | Pudotuskoe |
| fr | Essai de chute |
| ga | Tástáil titime |
| hr | Ispitivanje padom |
| hu | Ejtővizsgálat |
| it | Prova di caduta |
| ja | 落下試験 |
| ko | 낙하 시험 |
| lt | Kritimo bandymas |
| lv | Kritiena tests |
| mt | Test tal-waqgħa |
| nl | Valtest |
| pl | Test upadku |
| pt_BR | Teste de queda |
| pt_PT | Ensaio de queda |
| ro | Test de cădere |
| sk | Pádová skúška |
| sl | Preizkus padca |
| sv | Falltest |
| tr | Düşme testi |
| uk | Тест на падіння |
| vi | Thử rơi |
| zh_CN | 跌落测试 |

### Italian (it)

Italian (mitcad#2656) follows the terms of the CAD and CAM programs people
use in Italian and of Italian technical drawing (UNI, ISO), not
word-for-word translations. Its column is a table of its own, by the same
English terms as above. Style:

- The user is addressed with *tu*, as Italian software does ("Seleziona una
  faccia", "Vuoi salvare le modifiche?"); commands, buttons and menu items
  are imperatives ("Crea schizzo", "Salva", "Offset faccia"); hints and
  tooltips say the result first ("Chiudi facendo clic sul primo punto" or
  "Fai clic sul primo punto per chiudere").
- Sentence case, no English title case ("Create New Sketch" is "Crea nuovo
  schizzo"). The apostrophe of elision is the plain `'` (l'arco,
  dell'operazione, un'occorrenza).
- Numbers keep the decimal point the source writes, units and symbols stay
  (`mm`, `°`, `mm/min`, `rpm`).
- A model message that starts lowercase stays lowercase; English "a"/"an"
  before a kind takes the Italian article of its gender ("a face does not
  exist" is "una faccia non esiste", "a feature does not exist" is
  "un'operazione non esiste").
- Plurals: two forms, as Qt's rule for `it` has them: one for 1, the other
  for every other count, 0 included ("0 facce").
- Loan words that Italian CAD and CAM use as they are stay English and
  invariable: mesh, spline, loft, sweep, offset, layer, slicer, preset,
  template, texture, cache, toolpath only in the name of a format or an id.

| English | Italian (it) | Note |
|---|---|---|
| design | modello | the document; a new design: nuovo modello; an AI's model is modello linguistico |
| project | progetto | |
| Cloud project, Local project | progetto cloud, progetto locale | |
| version | versione | record a version: registra una versione; Version History: Cronologia versioni |
| repository | repository | remote: repository remoto |
| sync | sincronizzare | Sync: Sincronizza; a sync: sincronizzazione |
| edit lock | blocco di modifica | read-only: sola lettura |
| live updates | aggiornamenti in tempo reale | broker: broker |
| component | componente | |
| occurrence | occorrenza | not istanza (a block's) or copia (a pattern's) |
| body | corpo | solid body: corpo solido; surface body: corpo superficie; mesh body: corpo mesh |
| mesh | mesh | feminine, invariable: la mesh, le mesh; Convert Mesh: Converti mesh; Save as Mesh: Salva come mesh |
| feature | operazione | the timeline's items; a CAM operation is lavorazione |
| sketch | schizzo | Create Sketch: Crea schizzo; Finish Sketch: Termina schizzo |
| through the bodies (drawn) | attraverso i corpi | Sketches Through Bodies: Schizzi attraverso i corpi; Selection Through Bodies: Selezione attraverso i corpi; Show All Sketches, Hide All Sketches: Mostra tutti gli schizzi, Nascondi tutti gli schizzi |
| 3D sketch | schizzo 3D | Create 3D Sketch: Crea schizzo 3D; Convert to 3D Sketch: Converti in schizzo 3D; 3D Sketch Palette: Tavolozza schizzo 3D; route: percorso |
| text (sketch) | testo | anchor: ancoraggio; Position X, Y: Posizione X, Y; a text on a path: testo su percorso; QR code: codice QR |
| Flex (the tool and what it lays) | Flex | the item: elemento flessibile (elemento after the first mention); node: nodo; end of a pipe: estremità del tubo; twist: torsione; bend radius on edge: raggio di curvatura sul bordo; flat side: lato piatto; hose: tubo flessibile; wire: filo; strip: nastro |
| relation (3D sketch) | relazione | Relations: Relazioni; In plane: Nel piano; in-plane relation, Fix, dimension: relazione nel piano, fissaggio nel piano, quota nel piano; Align X: Allinea X; Keep Axis, Keep Plane: Mantieni sull'asse, Mantieni sul piano |
| On Sketch Plane | Sul piano di schizzo | Release from Plane: Rilascia dal piano; Release Plane: Rilascia piano |
| attach, detach (3D sketch) | collegare, scollegare | Attach: Collega; Detach: Scollega; linked reference: riferimento collegato; source: origine; Replace Reference: Sostituisci riferimento; reference curve: curva di riferimento; On Face: Sulla faccia |
| handle (3D sketch) | maniglia | tangent handle: maniglia tangente; anchor: ancoraggio; Pick Normal: Scegli normale; seen edge-on: visto di taglio |
| wall (grown from sketch curves) | parete | thin walls, ribs, webs: pareti sottili, nervature, anime; sketch plane: piano di schizzo; Thin Extrude: Estrusione sottile |
| profile | profilo | |
| curve | curva | |
| line | linea | |
| arc | arco | |
| circle | cerchio | |
| rectangle | rettangolo | |
| slot | asola | |
| spline | spline | feminine: la spline |
| point | punto | |
| vertex | vertice | |
| edge | spigolo | a body's edge; the border of a sheet or a page: bordo |
| face | faccia | a body's face |
| surface | superficie | Surface group: Superficie |
| plane | piano | construction plane: piano di costruzione |
| axis | asse | construction axis: asse di costruzione |
| construction geometry | geometria di costruzione | Construct group: Costruzione |
| constraint | vincolo | to constrain: vincolare |
| dimension | quota | Sketch Dimension: Quota schizzo; to dimension: quotare |
| parameter | parametro | user parameter: parametro utente |
| configuration | configurazione | option: opzione; row: riga; rule: regola; binding: associazione (a configuration's only; input bindings are associazioni dei tasti) |
| table | tabella | key column: colonna chiave; parameter column: colonna parametro |
| extrude | estrusione (estrudere) | Extrude: Estrusione, the command named by its feature as Revolve: Rivoluzione, Fillet: Raccordo |
| revolve | rivoluzione | Revolve: Rivoluzione |
| sweep | sweep | masculine, invariable: lo sweep |
| loft | loft | masculine, invariable: il loft |
| fillet | raccordo (raccordare) | |
| chamfer | smusso (smussare) | |
| shell | guscio | Shell: Guscio |
| draft | sformo | taper angle: angolo di sformo |
| hole | foro | clearance hole: foro passante; tapped: filettato; press fit: accoppiamento forzato |
| Normal (a hole's fit, between Fine and Coarse) | Medio | beside Fine and Grosso; never *Normale*, the label of the Normal direction (mitcad#5197) |
| thread | filettatura | |
| pattern | serie | rectangular: serie rettangolare; circular: serie circolare |
| mirror | specchio (specchiare) | Mirror: Specchio |
| offset | offset | Offset Face: Offset faccia; to offset: eseguire l'offset, spostare |
| split | dividere (divisione) | |
| combine | combina | join: unisci; cut: taglia; intersect: interseca |
| assembly | assieme | Assemble group: Assieme |
| joint | giunto | |
| ground, unground (an occurrence) | fissare, sbloccare | Ground: Fissa; Unground: Sblocca; grounded: fisso; the render environment's ground: terreno |
| flexible (an occurrence, a subassembly) | flessibile | Flexible: Flessibile; rigid: rigido |
| sheet metal | lamiera | flat pattern: sviluppo; bend: piega |
| drawing | tavola | the drawing document and its sheets; the act of drawing: disegno |
| view (a drawing's) | vista | base view: vista base; Flat Pattern View: vista sviluppo; projected: vista proiettata; section: sezione; detail: dettaglio; break: interruzione; parent view: vista padre; the 3D view: vista 3D |
| orientation cube | cubo di orientamento | its faces, in capitals: FRONTE, RETRO, SINISTRA, DESTRA, SOPRA, SOTTO |
| standard view | vista + direction | Front View: Vista frontale; Back View: Vista posteriore; Left View, Right View: Vista sinistra, Vista destra; Top View, Bottom View: Vista superiore, Vista inferiore; Isometric View: Vista isometrica; each a whole text |
| sheet (a drawing's) | foglio | template: template; title block: cartiglio; scale: scala; first/third angle: proiezione europea (primo diedro), proiezione americana (terzo diedro) |
| drawing symbols | simboli | balloon: pallinatura (a balloon: pallino); center mark: segno di centro; centerline: linea d'asse; datum label: identificatore di riferimento; feature control frame: riquadro di tolleranza; surface finish: rugosità superficiale; hatching: tratteggio; hole table: tabella fori |
| drawing dimensions | quotatura | ordinate: quote coordinate; baseline: quote in parallelo; chain: quote in serie; aligned: allineata |
| annotation | annotazione | |
| note | nota | |
| geometric tolerance | tolleranza geometrica | straightness: rettilineità; flatness: planarità; circularity: circolarità; cylindricity: cilindricità; profile of a line, of a surface: profilo di una linea, di una superficie; parallelism: parallelismo; perpendicularity: perpendicolarità; angularity: inclinazione; concentricity: concentricità; runout: oscillazione; datum: riferimento; fit: accoppiamento; deviation: scostamento; leader: linea di richiamo; characteristic: caratteristica |
| comment | commento | open: aperto; addressed (by an agent): gestito; resolved: risolto; resolution: risoluzione; retarget: riassegnare; pin: puntina |
| bill of materials | distinta base | |
| cut list | distinta di taglio | cut sheet: foglio di taglio |
| stock (cut list) | grezzo | stock length: lunghezza della barra; offcut: sfrido; kerf: spessore di taglio; running meters: metri lineari; grade (timber): classe di resistenza; finish: finitura; part number: codice articolo |
| opening (Build) | apertura | sill: davanzale; partition: tramezzo; rough opening: vano grezzo; top plate, bottom plate: corrente superiore, corrente inferiore |
| material | materiale | classes: Metal: metallo; Resin: resina; Wood: legno |
| material properties | proprietà del materiale | material dataset: dataset di materiali; Young's modulus: modulo di Young; Poisson's ratio: coefficiente di Poisson; yield strength: carico di snervamento; a material's variant: variante |
| built-in materials (their names) | materiali predefiniti | Steel: Acciaio; Stainless Steel: Acciaio inossidabile; Cast Iron: Ghisa; Aluminum: Alluminio; Copper: Rame; Brass: Ottone; Titanium: Titanio; ABS Plastic: Plastica ABS; PLA Plastic: Plastica PLA; Nylon: Nylon; Polycarbonate: Policarbonato; Glass: Vetro; Water: Acqua; Resin - Standard: Resina - standard; PA (Nylon): PA (nylon); ABS, ASA, PETG, PLA and TPU as they are |
| appearance | aspetto | |
| texture | texture | base color: colore base; roughness: rugosità; opacity: opacità; emission: emissione |
| property set | set di proprietà | property type: tipo di proprietà |
| design policy | criteri del modello | violation: violazione; sketch attachment: ancoraggio degli schizzi |
| timeline | cronologia | the feature history under the view |
| Browser | Browser | the panel; a web browser: browser web |
| Preferences | Preferenze | |
| command | comando | |
| command panel | pannello comando | float the panel: sgancia il pannello; dock it: ancora il pannello |
| AI assistant | assistente IA | AI Assistants (Preferences page): Assistenti IA |
| agent | agente | custom agent: agente personalizzato; custom command: comando personalizzato |
| chat, conversation | conversazione | New Conversation: Nuova conversazione; chat history: cronologia delle conversazioni |
| model (an AI's) | modello linguistico | modello alone is a design |
| sign in | accedere | sign-in: accesso; signed in: connesso |
| space, roles (MitCad Cloud) | spazio | Spaces: Spazi; My projects: I miei progetti; Shared with you: Condivisi con te; roles: Viewer: Visualizzatore; Reader: Lettore; Commenter: Commentatore; Editor: Editor; Manager: Gestore; Library Manager: Gestione librerie (its toolbar label: Gestione); Copy to My Projects: Copia nei miei progetti |
| API key | chiave API | |
| configuration (an assistant's) | configurazione | |
| extension (an assistant's) | estensione | |
| listener | servizio di ascolto | MitCad's listener for assistants |
| cache | cache | memory cache: cache in memoria; disk cache: cache su disco |
| formula | formula | Formula Editor: Editor formule; formula template: template di formula |
| expression | espressione | |
| parent (component) | componente padre | child: figlio |
| body transfer | trasferimento di corpi | |
| hybrid assembly | assieme ibrido | |
| snap | agganciare | snapped: agganciato; a snap: aggancio |
| preview | anteprima | |
| pick | scegliere | Pick Normal: Scegli normale; pick a face (in the view): scegli una faccia |
| select | selezionare | selection: selezione |
| navigation | navigazione | pan: panoramica; orbit: orbita; zoom: zoom; left, middle, right drag: trascinamento sinistro, centrale, destro; middle button: pulsante centrale; trackpad: trackpad; snapshot: istantanea |
| input bindings | associazioni dei tasti | navigation bindings: associazioni di navigazione; modifier keys: tasti modificatori; a configuration's binding: associazione |
| typed (a value) | digitato | a typed value: valore digitato; type the radius: digita il raggio |
| exit code, exit status | codice di uscita | |
| web viewer (a project's) | visualizzatore web | Update Web Viewer: Aggiorna visualizzatore web |
| layer (DXF, DWG, 3D print) | layer | masculine, invariable; never piano; layer height: altezza layer |
| view cube, orientation cube | cubo di orientamento | |
| root component | componente radice | the root's default name, Root: Radice |
| render environment | ambiente di rendering | light: luce; point, spot, area light: luce puntiforme, faretto, luce d'area; sun: sole; ground: terreno; exposure: esposizione; samples: campioni; denoise: riduzione del rumore; scene: scena; render worker: processo di rendering |
| motion study | studio del movimento | key: fotogramma chiave; step: passo |
| update | aggiornamento | release: versione; pre-release: versione preliminare; release notes: note di rilascio; channel: canale |
| report (to the developers) | segnalazione | feedback: feedback; bug report: segnalazione di errore; the kinds Bug, Tweak, Feature: Errore, Ritocco, Funzionalità; issue form: modulo di segnalazione; debug log: log di debug |
| render | renderizzare | rendering (the act and the picture): rendering |
| print (3D) | stampa 3D | slicer: slicer; to slice: eseguire lo slicing; print bed: piano di stampa |
| printer, process (3D print) | stampante, processo | plate: piatto; print value: valore di stampa; nozzle: ugello; filament: filamento; purge volumes: volumi di spurgo |
| preset (a slicer's) | preset | filament preset: preset filamento; variant: variante; built-in: predefinito; My library: La mia libreria |
| print (paper) | stampare | page: pagina; fit to page: adatta alla pagina; portrait/landscape: verticale/orizzontale |
| tolerance | tolleranza | |
| export | esportare | Export…: Esporta…; import: importare |
| stored bodies | corpi memorizzati | an imported file's; base feature: operazione base; replay: riprodurre |
| recover | ripristinare | autosave: salvataggio automatico; discard: scartare |
| library | libreria | library component: componente di libreria; supplier: fornitore |
| Start, Solid, Build, Make | Inizio, Solido, Costruisci, Produci | the tabs |
| 3D Print, Laser, CNC | Stampa 3D, Laser, CNC | the Make tabs; groups Slice: Slicing; Printers: Stampanti; Prepare: Prepara; Setup: Piazzamento; 2D Milling: Fresatura 2D; 3D Milling: Fresatura 3D; Turning: Tornitura; Toolpath: Percorso utensile |
| Create, Modify, Inspect, Insert, Select | Crea, Modifica, Analizza, Inserisci, Seleziona | the groups |
| Auto | Auto | an input's automatic value: Auto (%1) |
| Cancel | Annulla | every Cancel button; Undo is Annulla too, Redo Ripeti; OK stays OK; Apply: Applica; Close: Chiudi; Delete: Elimina; Edit: Modifica; Warning: Avviso |
| member (Build) | elemento strutturale | timber: legname; stud: montante; plate: corrente; joist: travetto; rafter: puntone; header: architrave; trimmer: montante di rinforzo |
| connector | connettore | junction: punto di giunzione |
| fastener | elemento di fissaggio | wood screw: vite per legno; nail: chiodo; set screw: grano |
| miter | quartabuono | a miter joint: giunto a quartabuono; butt: giunto di testa |
| frame (coordinates) | terna | mount frame: terna di montaggio |
| joint motion | rotazione, scorrimento | Turn Z: Rotazione Z; Slide Z: Scorrimento Z; rest: valore di riposo |
| driver, follower | movente, cedente | |
| Machine Elements | Organi di macchine | gears, pulleys and bearings |
| gear | ruota dentata | gears in mesh, a gear pair: ingranaggio; module: modulo; pressure angle: angolo di pressione; mesh (gears): ingranamento; backlash: gioco; profile shift: spostamento di profilo |
| pulley | puleggia | belt: cinghia; travel: corsa |
| bearing | cuscinetto | rolling element: corpo volvente |
| bore, hub, keyway | foro d'albero, mozzo, cava per linguetta | |
| mortise and tenon | mortasa e tenone | the command: Mortasa e tenone |
| equal spacing | spaziatura uniforme | |
| rail | binario | guide rail: binario di guida |
| section (loft) | sezione | |
| relief (sheet metal) | scarico | bend relief: scarico di piega |
| hem | orlo | |
| K-factor | fattore K | |
| stitch, unstitch | cucire, scucire | |
| patch | toppa | |
| thicken | ispessire | Thicken: Ispessisci |
| boss, rib (plastic) | torretta, nervatura | |
| Anaglyph 3D | Anaglifo 3D | stereo depth: profondità stereo; convergence: convergenza |
| suppressed (a feature) | soppresso | |
| pattern instance | copia | not occorrenza, an occurrence |
| helix, coil | elica | |
| replay (an import's history) | riproduzione | translated (an imported item): convertito; not translated: non convertito; decoded: decodificato |
| counterbore, countersink, counterdrill | lamatura, svasatura, controforatura | |
| heat-set insert | inserto a caldo | its hole: foro dell'inserto |
| nut pocket | sede per dado | width across flats: apertura chiave |
| print bridging (of a hole) | ponte | bridged: con ponte |
| stair run, riser, tread | rampa, alzata, pedata | landing: pianerottolo |
| prime tower (3D print) | torre di spurgo | brim: brim; skirt: skirt; raft: raft; ironing: stiratura; retraction: retrazione |
| key names | Shift, Ctrl, Alt, Enter | as on the keyboard, never translated (not Maiusc, Invio) |
| navigation bar, toolbar | barra di navigazione, barra degli strumenti | Pin to Navigation Bar: Fissa alla barra di navigazione; Unpin from Navigation Bar: Rimuovi dalla barra di navigazione; Pin to Toolbar: Fissa alla barra degli strumenti |
| node, twist (a flexible item laid through the model) | nodo, torsione | Delete Node: Elimina nodo; Set Twist: Imposta torsione; Reset Twist: Azzera torsione; tightest bend: curva più stretta; to route: instradare; an end: estremità |
| gravity, let hang, keep shape (a hanging cable) | gravità, lascia pendere, mantieni la forma | Let It Hang: Lascia pendere (Gravity: Gravità; Direction From: Direzione da; Clear Gravity: Rimuovi gravità; Damping: Smorzamento; Ends: Estremità; Start Pinned: Inizio fissato; End Pinned: Fine fissata); pinned: fissato (pin: fissa); let go: rilascia; hangs free: pende libero; settle, rest: assestarsi, a riposo; pulled tight: teso; fixed length: lunghezza fissa; slack: lasco |
| setup (CAM) | piazzamento | New Setup: Nuovo piazzamento; never impostazione or configurazione |
| operation (CAM) | lavorazione | Facing: Spianatura; Contour: Contornatura; Pocket: Svuotatura; Drill: Foratura; Adaptive Clearing: Sgrossatura adattiva; Rest Machining: Lavorazione del residuo |
| toolpath | percorso utensile | Generate: Genera; Simulate: Simula; Post Process…: Post-processa…; the program: programma |
| stock (CAM) | grezzo | stock body: corpo grezzo; margin: margine; stock to leave: sovrametallo |
| work zero, work offset | zero pezzo, origine pezzo | probe the work zero: rileva lo zero pezzo con la sonda; G54–G59 as they are |
| machine (CNC) | macchina | controller: controllo; travel: corsa; tool changer: cambio utensile; router: fresatrice CNC (pantografo); rapid: rapido; machine library: libreria macchine |
| tool (CAM) | utensile | flat end mill: fresa piatta; ball end mill: fresa sferica; bull nose end mill: fresa torica; drill: punta; chamfer mill: fresa per smussi; engraving cutter: fresa per incisione; cutter: fresa; tool library: libreria utensili |
| flute length | lunghezza tagliente | flutes: taglienti; stick-out: sporgenza; corner radius: raggio d'angolo; point angle: angolo di punta; shank: gambo; holder: portautensile; collet: pinza; collet nut: ghiera |
| spindle | mandrino | spindle speed: velocità del mandrino; coolant: refrigerante; flood: refrigerazione abbondante; mist: nebulizzato; air blast: getto d'aria |
| feed | avanzamento | plunge feed: avanzamento in tuffo; feeds and speeds: avanzamenti e velocità; climb, conventional: concorde, discorde |
| heights, depths (CAM) | altezze, profondità | clearance height: altezza di disimpegno; retract height: altezza di ritrazione; safe height: altezza di sicurezza; step down: passo verticale; stepover: passo laterale |
| entry (CAM) | attacco | plunge: tuffo; ramp: rampa; helix: elicoidale; lead in and out: attacco e uscita; engagement: angolo di impegno |
| holding tab | ponticello | peck drilling: foratura a scarico truciolo; canned cycle: ciclo fisso |
| acknowledge (a warning) | confermare | Acknowledge Warning: Conferma avviso; Acknowledge All Warnings: Conferma tutti gli avvisi; acknowledged: confermato; Show Again: Mostra di nuovo |
| toolbar labels | etichette della barra degli strumenti | Icons only: Solo icone; Labels under icons: Etichette sotto le icone; the buttons' short labels (the context `RibbonLabel`): Sketch: Schizzo; Section: Sezione |
| Fill Hole, Bridge (Form) | Riempi apertura, Ponte | an opening of the cage: apertura; quads: quadrilateri; segments: segmenti; whole openings: aperture intere |
| shared miter | quartabuono condiviso | Miter Shared: Condiviso; Meets end %1 of %2: Incontra l'estremità %1 di %2; Leans: Inclinazione |
| rip (sheet metal) | strappo (strappare) | Rip Edges: Spigoli di strappo; Bend Edges: Spigoli di piega; corner gap: gioco d'angolo; Convert to Sheet Metal: Converti in lamiera |
| layout (toolbars and menus) | layout | default layout: layout predefinito; Restore Default Layout: Ripristina layout predefinito; Move to Group: Sposta nel gruppo; Also Show in Group: Mostra anche nel gruppo |
| along sketch lines (Build) | lungo le linee dello schizzo | Chain: Catena; Place along sketch lines: Posiziona lungo le linee dello schizzo; edge frame: terna di spigolo; left square: lasciati a squadra |
| second direction (sketch pattern) | seconda direzione | Direction 2: Direzione 2; At Right Angles: Ad angolo retto; As Stored: Come memorizzato |
| Manage (the tab), other new tabs and groups | Gestisci | Parameters: Parametri; Configurations: Configurazioni; Rules: Regole; Design: Modello; Curves: Curve; Joinery: Falegnameria; Project / Intersect: Proietta / interseca; Customize Toolbar…: Personalizza barra degli strumenti…; Reset Toolbar: Ripristina barra degli strumenti; Recompute All: Ricalcola tutto |
| sheet process | processo della lastra | Metal: Metallo; Board: Cartone (corrugated board: cartone ondulato; fluted plastic sheet: plastica alveolare; folding carton: cartoncino pieghevole; corrugated polypropylene: polipropilene alveolare); Laser Sheet: Lastra laser; plate (laser-cut): lastra |
| bend allowance, bend deduction | compensazione di piega, deduzione di piega | Allowance (how the flat length is worked out): Calcolo dello sviluppo; per 90°: per 90° |
| crease (board) | cordonatura | to crease: cordonare; crease line: linea di cordonatura; Crease Table: Tabella cordonature; Crease Deduction: Deduzione di cordonatura; flute (corrugated board): onda, tipo di onda; along/across the flutes: lungo l'onda / trasversale all'onda; blank: fustellato |
| kerf (laser) | solco di taglio | kerf bend (living hinge): piega a intagli (cerniera flessibile); slit: intaglio; Slit Lattice: Reticolo di intagli; Row Pitch: Passo tra le righe |
| finger joint | giunto a dita | finger: dito; End Margin: Margine finale; T-nut slot: asola per dado a T; Mating Plate: Lastra accoppiata; Flat Pack: Kit piatto |
| glue flap | aletta di incollaggio | Taper: Rastremazione; End Inset: Rientro finale; Standard Box: Scatola standard |
| die line | tracciato di fustella | Export Die Line…: Esporta tracciato di fustella…; cut and crease lines: linee di taglio e cordonatura; engrave: incisione; score: rigatura; nest (parts on a sheet): disporre (nesting) |
| block (sketch) | blocco | block instance: istanza di blocco (not occorrenza, an occurrence; not copia, a pattern instance); base point: punto base; Create Block: Crea blocco; Insert Block: Inserisci blocco; Explode Block: Esplodi blocco; Edit Block: Modifica blocco; Finish Block: Termina blocco; Cancel Block: Annulla blocco; Sketch Blocks: Blocchi dello schizzo |
| Break, Split at Point, Blend Curve (sketch) | Spezza, Dividi nel punto, Curva di raccordo | Trim: Taglia; break (the drawing view's) stays interruzione |
| Extend to Meet (sketch) | Estendi fino all'incontro | Extend: Estendi; not Unisci, which is the body Join |
| Sheet Parts (the tab) | Lastre | the tab of sheet metal, board and laser-cut sheet; sheet metal itself stays lamiera, Convert to Sheet Metal stays Converti in lamiera |
| main menus | &File, &Modifica, &Visualizza, &Strumenti, A&iuto | Tools › Preferences: Strumenti › Preferenze |
| driven, driving dimension | quota guidata, quota pilota | Driven: Guidata; fully constrained: completamente vincolato; unconstrained: non vincolato; Auto Constrain: Vincola automaticamente |
| Fit Point Spline, Control Point Spline | Spline per punti di passaggio, Spline per punti di controllo | |
| explode | esplodere | exploded view: vista esplosa |
| box (the solid primitive) | parallelepipedo | Box, Cylinder, Sphere, Torus: Parallelepipedo, Cilindro, Sfera, Toro; a carton box: scatola; bounding box: riquadro di delimitazione |
| pieces (of a split body) | frammenti | not pezzi, which reads as components |
| interference | interferenza | wall thickness (a measure): spessore di parete; Home (the view): Vista iniziale; Share (a project): Condividi; Connect: Connetti |

### Simplified Chinese (zh_CN)

Simplified Chinese (mitcad#2650, `简体中文`) has its column as a table of
its own, row for row the rows of the table above, so that languages added
side by side do not edit the same lines. The terms are those of the CAD
programs used in mainland China and of the national standards (GB/T:
几何公差, 表面粗糙度, 第一角投影), not word-for-word translations.

Simplified Chinese style:

- **Punctuation.** Chinese sentences take full-width punctuation: `，。：；？！、`
  and the quotes `“”` around a name or value (`"%1"` is `“%1”`). Brackets
  are full-width `（）` around Chinese text and half-width `()` around
  what is only Latin letters, numbers, units, placeholders or a file
  filter (`(%1)`, `(mm)`, `(*.stl *.obj)`). A label's or a lead-in's colon is
  full-width (`名称：`, `%1：%2`). The ellipsis stays as the source writes it
  (`…` or `...`).
- **Spacing.** One half-width space between Chinese and Latin letters,
  digits or a placeholder (`草图 %1`, `3D 草图`, `%n 个实体`, `%1 mm`), none
  next to full-width punctuation. A source's leading or trailing space, a
  fragment's (`" and along their sides"`), stays.
- **Accelerators.** Chinese has no letters to underline: the source's
  accelerated letter goes in half-width brackets after the text, as Qt's
  own Chinese catalogue writes it (`&File` is `文件(&F)`, `&Open…` is
  `打开(&O)…`, `&Name:` is `名称(&N)：`).
- **Plurals.** Chinese has one plural form: a `%n` message has one
  `<numerusform>`, with a measure word (`%n 个实体`, `%n 条边`, `%n 个面`).
- **Commands and instructions.** A command names its action, verb and
  object (`Create Sketch`: `创建草图`); a command that makes a feature is
  named by the feature (`Extrude`: `拉伸`, `Fillet`: `圆角`). An instruction
  is a plain imperative (`Select a face`: `选择一个面`); `请` only where a
  dialog asks something of the user, and `您`, never `你`, where a sentence
  addresses the user. Labels of the ribbon (`RibbonName`, `RibbonLabel`),
  choices (`Choice`), column headers and buttons are short: two to four
  characters where an established term allows.
- **Messages.** The model's messages are whole Chinese sentences in the
  application's words, with no topological names or ids (`docs/ui-conventions.md`,
  "What a message says"); a value `%1` (a name, a number with its unit,
  another message) is put after a noun (`特征 %1`, `值 %1`) or before a
  colon.

| English | Simplified Chinese (zh_CN) | Note |
|---|---|---|
| design | 设计 | the document; a new design: 新建设计 |
| project | 项目 | |
| Cloud project, Local project | 云项目, 本地项目 | |
| version | 版本 | record a version: 记录版本; Version History: 版本历史 |
| repository | 仓库 | remote: 远程仓库 |
| sync | 同步 | Sync: 同步; a sync: 同步 |
| edit lock | 编辑锁 | read-only: 只读 |
| live updates | 实时更新 | broker: 消息代理 |
| component | 零部件 | |
| occurrence | 实例 | not 副本, a pattern instance; not 块参照, a block instance |
| body | 实体 | solid body: 实心实体; a solid (closed): 实心体; surface body: 曲面实体; mesh body: 网格实体 |
| mesh | 网格 | Convert Mesh: 转换网格; Save as Mesh: 另存为网格 |
| feature | 特征 | |
| sketch | 草图 | Create Sketch: 创建草图; Finish Sketch: 完成草图 |
| through the bodies (drawn) | 透过实体 | Sketches Through Bodies: 透过实体显示草图; Selection Through Bodies: 透过实体选择; Show All Sketches, Hide All Sketches: 显示所有草图, 隐藏所有草图 |
| 3D sketch | 3D 草图 | Create 3D Sketch: 创建 3D 草图; Convert to 3D Sketch: 转换为 3D 草图; 3D Sketch Palette: 3D 草图选项板; route (a 3D sketch's path): 路径 |
| text (sketch) | 文字 | anchor (a text's): 锚点; Position X, Y: 位置 X, Y; a text on a path: 沿路径文字; QR code: 二维码 |
| Flex (the tool and what it lays) | Flex | the item: 柔性件; node: 节点; end of a pipe: 管端; twist: 扭转; bend radius on edge: 侧向弯曲半径; flat side: 平侧; hose: 软管; wire: 导线; strip: 带材 |
| relation (3D sketch) | 关系 | a 3D sketch's constraint; Relations: 关系; In plane: 在平面内; in-plane relation, Fix, dimension: 平面内关系, 平面内固定, 平面内尺寸; Align X: 对齐 X; Keep Axis, Keep Plane: 保持在轴上, 保持在平面上 |
| On Sketch Plane | 在草图平面上 | the relation; Release from Plane: 从平面释放; Release Plane: 释放平面 |
| attach, detach (3D sketch) | 附着, 分离 | Attach: 附着; Detach: 分离; linked reference: 链接参考; source: 源; Replace Reference: 替换参考; reference curve: 参考曲线; On Face (a point on a face): 在面上 |
| handle (3D sketch) | 控制柄 | tangent handle: 切线控制柄; anchor: 锚点; Pick Normal: 拾取法向; seen edge-on: 侧视成线 |
| wall (grown from sketch curves) | 壁 | thin walls, ribs, webs: 薄壁, 筋, 腹板; sketch plane: 草图平面; Thin Extrude: 薄壁拉伸 |
| profile | 轮廓 | |
| curve | 曲线 | |
| line | 直线 | |
| arc | 圆弧 | |
| circle | 圆 | |
| rectangle | 矩形 | |
| slot | 槽口 | |
| spline | 样条曲线 | |
| point | 点 | |
| vertex | 顶点 | |
| edge | 边 | |
| face | 面 | a body's face |
| surface | 曲面 | the surface of a face; Surface group: 曲面 |
| plane | 平面 | construction plane: 构造平面 |
| axis | 轴 | construction axis: 构造轴 |
| construction geometry | 构造几何 | Construct group: 构造 |
| constraint | 约束 | |
| dimension | 尺寸 | Sketch Dimension: 草图尺寸 |
| parameter | 参数 | user parameter: 用户参数 |
| configuration | 配置 | option: 选项; row: 行; rule: 规则; binding: 绑定 (a configuration's only; input bindings are 输入绑定) |
| table | 表格 | key column: 键列; parameter column: 参数列 |
| extrude | 拉伸 | |
| revolve | 旋转 | |
| sweep | 扫掠 | |
| loft | 放样 | |
| fillet | 圆角 | |
| chamfer | 倒角 | |
| shell | 抽壳 | the feature; a shell of faces (topology): 壳 |
| draft | 拔模 | taper angle: 拔模角 |
| hole | 孔 | clearance hole: 过孔; tapped: 螺纹孔; press fit: 压配合 |
| Normal (a hole's fit, between Fine and Coarse) | 中等 | beside 精密 and 粗糙; never 法向, the normal direction (mitcad#5197) |
| thread | 螺纹 | |
| pattern | 阵列 | rectangular: 矩形阵列; circular: 环形阵列 |
| mirror | 镜像 | |
| offset | 偏移 | Offset Face: 偏移面 |
| split | 分割 | |
| combine | 组合 | join: 合并; cut: 剪切; intersect: 相交 |
| assembly | 装配 | Assemble group: 装配 |
| joint | 联接 | |
| ground, unground (an occurrence) | 固定, 取消固定 | Ground: 固定; Unground: 取消固定; grounded: 已固定; never 接地 (electrical earthing); the render environment's ground: 地面 |
| flexible (an occurrence, a subassembly) | 柔性 | Flexible: 柔性; its own joints move in its parent; rigid there: 刚性 |
| sheet metal | 钣金 | flat pattern: 展开图; bend: 折弯 |
| drawing | 工程图 | |
| view (a drawing's) | 视图 | base view: 基础视图; Flat Pattern View: 展开图视图 (mitcad#2446); projected: 投影视图; section: 剖视图; detail: 局部视图; break: 断裂视图; parent view: 父视图; the 3D view: 3D 视图 |
| orientation cube | 方向立方体 | its faces: 前, 后, 左, 右, 上, 下 (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| standard view | 视图 by direction | Front View: 前视图; Back View: 后视图; Left View, Right View: 左视图, 右视图; Top View, Bottom View: 俯视图, 仰视图; Isometric View: 等轴测视图; each a whole text, never a name put into "%1 View" (mitcad#1687) |
| sheet (a drawing's) | 图纸 | template: 模板; title block: 标题栏; scale: 比例; first/third angle: 第一角投影, 第三角投影 |
| drawing symbols | 符号 | balloon: 零件序号; center mark: 中心标记; centerline: 中心线; datum label: 基准符号; feature control frame: 几何公差框格; surface finish: 表面粗糙度; hatching: 剖面线; hole table: 孔表 |
| drawing dimensions | 尺寸标注 | ordinate: 坐标尺寸; baseline: 基线尺寸; chain: 链式尺寸; aligned: 对齐尺寸 |
| annotation | 注解 | |
| note | 注释 | |
| geometric tolerance | 几何公差 | straightness: 直线度; flatness: 平面度; circularity: 圆度; cylindricity: 圆柱度; profile of a line, of a surface: 线轮廓度, 面轮廓度; parallelism: 平行度; perpendicularity: 垂直度; angularity: 倾斜度; concentricity: 同轴度; runout: 跳动; datum: 基准; fit: 配合; deviation: 偏差; leader: 引线; characteristic (GD&T): 公差特征 |
| comment | 评论 | open: 未解决; addressed (by an agent): 已处理; resolved: 已解决; resolution: 解决说明; retarget: 重新定位; pin: 图钉 |
| bill of materials | 物料清单 | |
| cut list | 下料清单 | cut sheet: 下料图 |
| stock (cut list) | 坯料 | stock length: 坯料长度; offcut: 余料; kerf: 锯缝; running meters: 延米; grade (timber): 强度等级; finish: 表面处理; part number: 零件编号 |
| opening (Build) | 洞口 | sill: 窗台; partition: 隔墙; rough opening: 毛洞口; top plate, bottom plate: 顶梁, 底梁 |
| material | 材料 | classes: Metal: 金属; Resin: 树脂; Wood: 木材 |
| material properties | 材料属性 | material dataset: 材料数据集; Young's modulus: 杨氏模量; Poisson's ratio: 泊松比; yield strength: 屈服强度; a material's variant: 变体 |
| built-in materials (their names) | 内置材料 | Steel: 钢; Stainless Steel: 不锈钢; Cast Iron: 铸铁; Aluminum: 铝; Copper: 铜; Brass: 黄铜; Titanium: 钛; ABS Plastic: ABS 塑料; PLA Plastic: PLA 塑料; Nylon: 尼龙; Polycarbonate: 聚碳酸酯; Glass: 玻璃; Water: 水; Resin - Standard: 树脂 - 标准; the base library's PA (Nylon): PA (尼龙); ABS, ASA, PETG, PLA and TPU as they are; shown translated, stored in English (mitcad#1689) |
| appearance | 外观 | |
| texture | 纹理 | base color: 基色; roughness: 粗糙度; opacity: 不透明度; emission: 自发光 |
| property set | 属性集 | property type: 属性类型 |
| design policy | 设计规范 | violation: 违规; sketch attachment: 草图附着 |
| timeline | 时间轴 | |
| Browser | 浏览器 | the panel |
| Preferences | 首选项 | |
| command | 命令 | |
| command panel | 命令面板 | float the panel: 浮动面板; dock it: 停靠面板 |
| AI assistant | AI 助手 | AI Assistants (Preferences page): AI 助手 |
| agent | 智能体 | custom agent: 自定义智能体; custom command: 自定义命令 |
| chat, conversation | 对话 | New Conversation: 新建对话; chat history: 对话历史 |
| model (an AI's) | 模型 | language model: 语言模型; never 设计, which is a design |
| sign in | 登录 | sign-in: 登录; signed in: 已登录 |
| space, roles (MitCad Cloud) | 空间 | Spaces: 空间; My projects: 我的项目; Shared with you: 与您共享; roles: Viewer: 查看者; Reader: 阅读者; Commenter: 评论者; Editor: 编辑者; Manager: 管理者; Library Manager: 库管理器 (its toolbar label: 管理器); Copy to My Projects: 复制到我的项目 |
| API key | API 密钥 | |
| configuration (an assistant's) | 设置 | a design's configuration: 配置 |
| extension (an assistant's) | 扩展 | |
| listener | 监听器 | MitCad's listener for assistants |
| cache | 缓存 | memory cache: 内存缓存; disk cache: 磁盘缓存 |
| formula | 公式 | Formula Editor: 公式编辑器; formula template: 公式模板 |
| expression | 表达式 | |
| parent (component) | 父零部件 | |
| body transfer | 实体转移 | |
| hybrid assembly | 混合装配 | |
| snap | 捕捉 | snapped: 已捕捉 |
| preview | 预览 | |
| pick | 拾取 | |
| select | 选择 | selection: 选择 |
| navigation | 导航 | pan: 平移; orbit: 环绕; zoom: 缩放; left, middle, right drag: 左键拖动, 中键拖动, 右键拖动; middle button: 中键; trackpad: 触控板; snapshot: 快照 |
| input bindings | 输入绑定 | navigation bindings: 导航绑定; modifier keys: 修饰键; a configuration's binding: 绑定 |
| typed (a value) | 输入的 | a typed value: 输入值; type the radius: 输入半径 |
| exit code, exit status | 退出代码 | |
| web viewer (a project's) | 网页查看器 | Update Web Viewer: 更新网页查看器 |
| layer (DXF, DWG, 3D print) | 图层 (DXF, DWG), 层 (3D print) | never 平面, which is a plane; layer height: 层高 |
| view cube, orientation cube | 方向立方体 | its faces: 前, 后, 左, 右, 上, 下 |
| root component | 根零部件 | the root's default name, Root: 根 |
| render environment | 渲染环境 | light: 光源; point, spot, area light: 点光源, 聚光灯, 面光源; sun: 太阳; ground: 地面; exposure: 曝光; samples: 采样; denoise: 降噪; scene: 场景; render worker: 渲染进程 |
| motion study | 运动研究 | key: 关键帧; step: 步 |
| update | 更新 | release: 发行版; pre-release: 预发行版; release notes: 发行说明; channel: 通道 |
| report (to the developers) | 报告 | feedback: 反馈; bug report: 错误报告; the report kinds Bug, Tweak, Feature: 错误, 改进, 新功能; issue form: 问题表单; debug log: 调试日志 |
| render | 渲染 | |
| print (3D) | 3D 打印 | slicer: 切片软件; print bed: 打印平台 |
| printer, process (3D print) | 打印机, 工艺 | plate: 打印板; print value: 打印参数; nozzle: 喷嘴; filament: 耗材; purge volumes: 冲刷体积 |
| preset (a slicer's) | 预设 | filament preset: 耗材预设; variant: 变体; built-in: 内置; My library: 我的库 |
| print (paper) | 打印 | page: 页面; fit to page: 适合页面; portrait/landscape: 纵向/横向 |
| tolerance | 公差 | a fit's or a drawing's; the geometric tolerance of a computation or an import (0.01 mm): 容差 |
| export | 导出 | Export…: 导出…; import: 导入 |
| stored bodies | 存储的实体 | an imported file's; base feature: 基础特征; replay: 重放 |
| recover | 恢复 | autosave: 自动保存; discard: 放弃 |
| library | 库 | library component: 库零部件; supplier: 供应商 |
| Start, Solid, Build, Make | 开始, 实体, 建造, 制造 | the tabs |
| 3D Print, Laser, CNC | 3D 打印, 激光, CNC | the Make workspace's tabs; its groups Slice: 切片, Printers: 打印机, Prepare: 准备, Setup: 装夹, 2D Milling: 2D 铣削, 3D Milling: 3D 铣削, Turning: 车削, Toolpath: 刀具路径 |
| Create, Modify, Inspect, Insert, Select | 创建, 修改, 检查, 插入, 选择 | the groups |
| Auto | 自动 | an input's automatic value: 自动 (%1) |
| Cancel | 取消 | every Cancel button, Qt's own dialogs too; OK: 确定; Apply: 应用; Close: 关闭 |
| member (Build) | 构件 | timber: 木材; stud: 立柱; plate: 横梁; joist: 搁栅; rafter: 椽子; header: 过梁; trimmer: 洞口边柱 |
| connector | 连接件 | junction: 交接处 |
| fastener | 紧固件 | wood screw: 木螺钉; nail: 钉子; set screw: 紧定螺钉 |
| miter | 斜接 | butt: 对接 |
| frame (coordinates) | 坐标系 | mount frame: 安装坐标系 |
| joint motion | 转动, 滑动 | Turn Z: 转动 Z; Slide Z: 滑动 Z; rest: 静止值 |
| driver, follower | 主动件, 从动件 | |
| Machine Elements | 机械元件 | the Create menu's group of gears, pulleys and bearings |
| gear | 齿轮 | module: 模数; pressure angle: 压力角; mesh (gears): 啮合; backlash: 侧隙; profile shift: 变位 |
| pulley | 带轮 | belt: 皮带; travel: 行程 |
| bearing | 轴承 | rolling element: 滚动体 |
| bore, hub, keyway | 轴孔, 轮毂, 键槽 | |
| mortise and tenon | 榫卯 | the command: 榫卯连接 |
| equal spacing | 等间距 | |
| rail | 导轨 | guide rail: 导轨 |
| section (loft) | 截面 | |
| relief (sheet metal) | 止裂槽 | bend relief: 折弯止裂槽 |
| hem | 卷边 | |
| K-factor | K 因子 | |
| stitch, unstitch | 缝合, 取消缝合 | |
| patch | 修补 | |
| thicken | 加厚 | |
| boss, rib (plastic) | 凸台, 加强筋 | |
| Anaglyph 3D | 红青立体 | stereo depth: 立体深度; convergence: 会聚 |
| suppressed (a feature) | 已抑制 | suppress: 抑制; unsuppress: 取消抑制 |
| pattern instance | 副本 | not 实例, an occurrence; a geometric pattern: 阵列 |
| control cage | 控制网格 | the cage edited in Form: 造型 |
| Autoselect profile groups | 投影轮廓, 绘制轮廓, 混合轮廓 | Drawings here means profiles made from drawn sketch curves. |
| helix, coil | 螺旋线, 螺旋 | a helix curve: 螺旋线; the Coil feature: 螺旋 |
| replay (an import's history) | 重放 | translated (an imported item): 已转换; not translated: 不转换; decoded: 已解码 |
| counterbore, countersink, counterdrill | 柱形沉孔, 锥形沉孔, 钻尖沉孔 | The counterdrill has a conical floor under the wider cylindrical part. |
| press fit | 过盈配合 | crush ribs: 可压溃筋 |
| heat-set insert | 热熔螺母 | its hole: 热熔螺母孔 |
| nut pocket | 螺母槽 | width across flats: 对边宽度 |
| print bridging (of a hole) | 打印搭桥 | bridged: 已搭桥 |
| stair run, riser, tread | 梯段, 踢面, 踏面 | landing: 平台 |
| prime tower (3D print) | 擦拭塔 | brim: 边缘; skirt: 裙边; raft: 底座; ironing: 熨烫; retraction: 回抽 |
| key names | Shift, Ctrl, Alt, Enter | as on the keyboard, never translated |
| navigation bar, toolbar | 导航栏, 工具栏 | Pin to Navigation Bar: 固定到导航栏; Unpin from Navigation Bar: 从导航栏取消固定; Pin to Toolbar: 固定到工具栏 |
| node, twist (a flexible item laid through the model) | 节点, 扭转 | Delete Node: 删除节点; Set Twist: 设置扭转; Reset Twist: 重置扭转; tightest bend: 最小弯曲半径; to route: 布线; an end (of a pipe or an item): 端部 |
| gravity, let hang, keep shape (a hanging cable) | 重力, 自然下垂, 保持形状 | Let It Hang: 自然下垂 (its panel's Gravity: 重力; Direction From: 方向参考; Clear Gravity: 清除重力; Damping: 阻尼; Ends: 端部; Start Pinned: 起点固定; End Pinned: 终点固定); pinned: 固定; let go (a node): 释放; hangs free: 自由悬挂; settle, rest: 稳定, 静止; pulled tight: 拉紧; fixed length: 固定长度; slack: 松弛 |
| setup (CAM) | 装夹 | New Setup: 新建装夹; never 设置, which is a setting |
| operation (CAM) | 工序 | Facing: 端面铣; Contour: 轮廓; Pocket: 型腔; Drill: 钻孔; Adaptive Clearing: 自适应清除; Rest Machining: 残料加工; contour (the operation) in a sentence: 轮廓加工 |
| toolpath | 刀具路径 | Generate: 生成; Simulate: 仿真; Post Process…: 后处理…; the program: 程序 |
| stock (CAM) | 毛坯 | stock body: 毛坯实体; margin: 余量; stock to leave: 预留余量 |
| work zero, work offset | 工件零点, 工件坐标系 | probe the work zero: 探测工件零点; G54–G59 as they are |
| machine (CNC) | 机床 | controller: 控制器; travel: 行程; tool changer: 换刀装置; router: 雕刻机; rapid: 快速移动; machine library: 机床库 |
| tool (CAM) | 刀具 | flat end mill: 平底立铣刀; ball end mill: 球头立铣刀; bull nose end mill: 圆鼻立铣刀; drill: 钻头; chamfer mill: 倒角铣刀; engraving cutter: 雕刻刀; cutter: 刀具; tool library: 刀具库 |
| flute length | 刃长 | flutes: 刃数; stick-out: 伸出长度; corner radius: 刀尖圆角半径; point angle: 顶角; shank: 刀杆; holder: 刀柄; collet: 夹头; collet nut: 夹头螺母 |
| spindle | 主轴 | spindle speed: 主轴转速; coolant: 冷却; flood: 浇注冷却; mist: 喷雾冷却; air blast: 吹气 |
| feed | 进给 | plunge feed: 下刀进给; feeds and speeds: 进给与转速; climb, conventional: 顺铣, 逆铣 |
| heights, depths (CAM) | 高度, 深度 | clearance height: 间隙高度; retract height: 退刀高度; safe height: 安全高度; step down: 每层切深; stepover: 步距 |
| entry (CAM) | 进刀 | plunge: 垂直下刀; ramp: 斜坡下刀; helix: 螺旋下刀 (a helix curve is 螺旋线); lead in and out: 进刀和退刀圆弧; engagement: 切入角 |
| holding tab | 连接桥 | peck drilling: 啄钻; canned cycle: 固定循环 |
| acknowledge (a warning) | 确认 | Acknowledge Warning: 确认警告; Acknowledge All Warnings: 确认所有警告; acknowledged: 已确认; Show Again: 再次显示 (mitcad#1935) |
| toolbar labels | 工具栏标签 | Icons only: 仅图标; Labels under icons: 图标下方显示标签; the buttons' short labels (the context `RibbonLabel`): Sketch: 草图; Section: 剖切 |
| Fill Hole, Bridge (Form) | 填充孔洞, 桥接 | an opening of the cage: 开口; quads: 四边形; segments: 段; whole openings: 整个开口 (mitcad#1941) |
| shared miter | 共享斜接 | Miter Shared (the choice): 共享; the component an end meets: 相接零部件; Meets end %1 of %2: 与 %2 的端部 %1 相接; Leans: 倾斜 (mitcad#1940) |
| rip (sheet metal) | 切口 | Rip Edges: 切口边; Bend Edges: 折弯边; corner gap: 角间隙; Convert to Sheet Metal: 转换为钣金 (mitcad#1949) |
| layout (toolbars and menus) | 布局 | default layout: 默认布局; Restore Default Layout: 恢复默认布局; Move to Group: 移至组; Also Show in Group: 同时在组中显示 (mitcad#1951) |
| along sketch lines (Build) | 沿草图线 | Chain: 链; Place along sketch lines: 沿草图线放置; edge frame: 边坐标系; left square: 保持方正 (mitcad#1965) |
| second direction (sketch pattern) | 第二方向 | Direction 2: 方向 2; At Right Angles: 垂直; As Stored: 按存储 (mitcad#1969) |
| Manage (the tab), other new tabs and groups | 管理 | Parameters: 参数; Configurations: 配置; Rules: 规则; Design: 设计; Curves: 曲线; Joinery: 木工连接; Project / Intersect: 投影 / 相交; Customize Toolbar…: 自定义工具栏…; Reset Toolbar: 重置工具栏; Recompute All: 全部重新计算 (mitcad#1975) |
| sheet process | 板材工艺 | Metal: 金属; Board: 纸板 (cardboard, corrugated board, fluted plastic sheet: 纸板, 瓦楞纸板, 中空塑料板; folding carton: 折叠纸盒; corrugated polypropylene: 中空 PP 板); Laser Sheet: 激光板材; plate (laser-cut): 板 |
| bend allowance, bend deduction | 折弯余量, 折弯扣除 | Allowance (how the flat length is worked out): 展开计算; per 90°: 每 90° |
| crease (board) | 压痕 | to crease: 压痕; creasing, crease line: 压痕, 压痕线; Crease Table: 压痕表; Crease Deduction: 压痕扣除; flute (corrugated board): 楞, 楞型; along/across the flutes: 顺楞/横楞; blank: 坯料 |
| kerf (laser) | 切缝 | kerf bend (living hinge): 切缝折弯 (活动铰链); slit: 割缝; Slit Lattice: 割缝阵列; Row Pitch: 行距 |
| finger joint | 指接 | finger: 指; End Margin: 端部余量; T-nut slot: T 型螺母槽; Mating Plate: 配合板; Flat Pack: 平板组装 |
| glue flap | 粘合舌 | Taper: 收窄; End Inset: 端部内缩; Standard Box: 标准盒 |
| die line | 刀模线 | Export Die Line…: 导出刀模线…; cut and crease lines: 切割线和压痕线; engrave: 雕刻; score: 刻痕; nest (parts on a sheet): 排样 |
| block (sketch) | 块 | block instance: 块参照 (not 实例, an occurrence; not 副本, a pattern instance); base point: 基点; Create Block: 创建块; Insert Block: 插入块; Explode Block: 分解块; Edit Block: 编辑块; Finish Block: 完成块; Cancel Block: 取消块; Sketch Blocks: 草图块 |
| Break, Split at Point, Blend Curve (sketch) | 打断, 在点处分割, 混合曲线 | Trim: 修剪; break (the drawing view's): 断裂 |
| Extend to Meet (sketch) | 延伸至相交 | Extend: 延伸; not 合并, which is the body Join (mitcad#2178) |
| Sheet Parts (the tab) | 板件 | the tab of sheet metal, board and laser-cut sheet (mitcad#2602); sheet metal itself stays 钣金, Convert to Sheet Metal stays 转换为钣金 |

### Ukrainian (uk)

Ukrainian follows terminology used in Ukrainian courses on [3D CAD modelling](https://elib.lntu.edu.ua/sites/default/files/elib_upload/%D0%91%D1%83%D0%BB%D1%96%D0%BA%20%D0%92%D1%96%D1%82%D0%B0%D0%BB%D1%96%D0%B9/page32.html)
and [machine elements](https://elib.lntu.edu.ua/sites/default/files/elib_upload/%D0%94%D0%B5%D1%82%D0%B0%D0%BB%D1%96%20%D0%BC%D0%B0%D1%88%D0%B8%D0%BD%20%D0%95%D0%9B%D0%9F%202016/page21.html).

Prefer a short imperative for Ukrainian commands and instructions, such as
«Виберіть грань». Use «проєкт» and «з’єднання», and keep UI labels and
catalogues consistent. For displayed counts with `%n`, provide the
forms for 1, 2–4 and 0 or 5 and above, as
selected by Qt using the last digits of the number. For example, 1 and
21 use the first form, 2 and 22 use the second, and 0, 5 and 11 use the
third. In a
selection count that uses `%1` for all non-singular values, use a
count label such as «граней: %1» so it works for both 2 and 5.

Use `відгин листа` for a bent sheet wall and `полиця` for a structural profile’s flange. The shared command caption `Фланець` also names a bearing’s flange.
The interface uses the system font. Its Ukrainian letters include і, ї, є and ґ.

| English | Ukrainian (uk) | Note |
|---|---|---|
| design | модель | The CAD document. |
| project | проєкт |  |
| Cloud project, Local project | хмарний проєкт, локальний проєкт |  |
| version | версія |  |
| repository | репозиторій |  |
| sync | синхронізувати; синхронізація |  |
| edit lock | блокування редагування |  |
| live updates | оновлення в реальному часі |  |
| component | компонент |  |
| occurrence | екземпляр компонента | A placed instance of a component. |
| body | тіло | Solid body: тверде тіло. Surface body: поверхневе тіло. Mesh body: сіткове тіло. |
| mesh | сітка |  |
| feature | операція |  |
| sketch | ескіз |  |
| through the bodies (drawn) | крізь тіла |  |
| 3D sketch | 3D-ескіз |  |
| text (sketch) | текст |  |
| Flex (the tool and what it lays) | Flex; гнучкий елемент |  |
| relation (3D sketch) | зв’язок |  |
| On Sketch Plane | На площині ескізу |  |
| attach, detach (3D sketch) | прив’язати, від’єднати |  |
| handle (3D sketch) | маркер |  |
| wall (grown from sketch curves) | стінка |  |
| profile | профіль |  |
| curve | крива |  |
| line | лінія |  |
| arc | дуга |  |
| circle | коло |  |
| rectangle | прямокутник |  |
| slot | паз |  |
| spline | сплайн |  |
| point | точка |  |
| vertex | вершина |  |
| edge | ребро |  |
| face | грань |  |
| surface | поверхня |  |
| plane | площина |  |
| axis | вісь |  |
| construction geometry | допоміжна геометрія | A construction set is набір допоміжної геометрії. |
| constraint | обмеження |  |
| dimension | розмір |  |
| parameter | параметр |  |
| configuration | конфігурація |  |
| table | таблиця |  |
| extrude | витягування |  |
| revolve | обертання |  |
| sweep | протягування вздовж траєкторії | Ribbon caption: Протягування. |
| loft | перехід за перерізами | Ribbon caption: Перехід. |
| fillet | заокруглення |  |
| chamfer | фаска |  |
| shell | оболонка |  |
| draft | ухил |  |
| hole | отвір |  |
| Normal (a hole's fit, between Fine and Coarse) | Середній | beside Точний and Грубий; never *Нормальний*, the label of the Normal direction (mitcad#5197) |
| thread | різьба |  |
| pattern | масив |  |
| mirror | дзеркальне відображення |  |
| offset | зміщення |  |
| split | розділити |  |
| combine | об’єднати |  |
| assembly | складання |  |
| joint | з’єднання |  |
| ground, unground (an occurrence) | зафіксувати, зняти фіксацію |  |
| flexible (an occurrence, a subassembly) | гнучкий |  |
| sheet metal | листовий метал |  |
| drawing | креслення |  |
| view (a drawing's) | вигляд | Flat Pattern View: Вигляд розгортки. |
| orientation cube | куб орієнтації |  |
| standard view | стандартний вигляд |  |
| sheet (a drawing's) | аркуш |  |
| drawing symbols | умовні позначення |  |
| drawing dimensions | нанесення розмірів |  |
| annotation | анотація |  |
| note | примітка |  |
| geometric tolerance | геометричний допуск |  |
| comment | коментар |  |
| bill of materials | специфікація |  |
| cut list | список розкрою |  |
| stock (cut list) | заготовка |  |
| opening (Build) | проріз |  |
| material | матеріал |  |
| material properties | властивості матеріалу |  |
| built-in materials (their names) | вбудовані матеріали |  |
| appearance | зовнішній вигляд |  |
| texture | текстура |  |
| property set | набір властивостей |  |
| design policy | правила моделі |  |
| timeline | шкала операцій |  |
| Browser | Дерево моделі |  |
| Preferences | Налаштування |  |
| command | команда |  |
| command panel | панель команди |  |
| AI assistant | ШІ-помічник |  |
| agent | агент |  |
| chat, conversation | розмова |  |
| model (an AI's) | мовна модель |  |
| sign in | увійти |  |
| space, roles (MitCad Cloud) | простір | Spaces: Простори; My projects: Мої проєкти; Shared with you: Надані вам; roles: Viewer: Глядач; Reader: Читач; Commenter: Коментатор; Editor: Редактор; Manager: Менеджер; Library Manager: Менеджер бібліотек; Copy to My Projects: Копіювати в мої проєкти |
| API key | ключ API |  |
| configuration (an assistant's) | налаштування |  |
| extension (an assistant's) | розширення |  |
| listener | слухач |  |
| cache | кеш |  |
| formula | формула |  |
| expression | вираз |  |
| parent (component) | батьківський компонент |  |
| body transfer | перенесення тіла |  |
| hybrid assembly | гібридне складання |  |
| snap | прив’язати |  |
| preview | попередній перегляд |  |
| pick | вказати |  |
| select | вибрати |  |
| navigation | навігація |  |
| input bindings | призначення клавіш і кнопок |  |
| typed (a value) | введений |  |
| exit code, exit status | код завершення |  |
| web viewer (a project's) | вебпереглядач |  |
| layer (DXF, DWG, 3D print) | шар |  |
| view cube, orientation cube | куб орієнтації |  |
| root component | кореневий компонент |  |
| render environment | середовище візуалізації |  |
| motion study | аналіз руху |  |
| update | оновлення |  |
| report (to the developers) | звіт |  |
| render | візуалізувати |  |
| print (3D) | 3D-друк |  |
| printer, process (3D print) | принтер, процес |  |
| preset (a slicer's) | попереднє налаштування |  |
| print (paper) | друкувати |  |
| tolerance | допуск |  |
| export | експортувати |  |
| stored bodies | збережені тіла |  |
| recover | відновити |  |
| library | бібліотека |  |
| Start, Solid, Build, Make | Початок, Тіла, Побудова, Виготовлення |  |
| 3D Print, Laser, CNC | 3D-друк, Лазер, ЧПК |  |
| Create, Modify, Inspect, Insert, Select | Створити, Змінити, Аналіз, Вставити, Вибрати |  |
| Auto | Авто |  |
| Cancel | Скасувати |  |
| member (Build) | елемент конструкції |  |
| connector | з’єднувач |  |
| fastener | кріпильний елемент |  |
| miter | з’єднання на вус |  |
| frame (coordinates) | система координат |  |
| joint motion | обертання, ковзання |  |
| driver, follower | ведучий, ведений |  |
| Machine Elements | Деталі машин |  |
| gear | зубчасте колесо |  |
| pulley | шків |  |
| bearing | підшипник |  |
| bore, hub, keyway | отвір вала, маточина, шпонковий паз |  |
| mortise and tenon | гніздо і шип |  |
| equal spacing | рівні проміжки |  |
| rail | напрямна |  |
| section (loft) | переріз |  |
| relief (sheet metal) | розвантажувальний виріз |  |
| hem | підгин крайки |  |
| K-factor | коефіцієнт K |  |
| stitch, unstitch | зшити, розшити |  |
| patch | латка |  |
| thicken | потовщити |  |
| boss, rib (plastic) | бобишка, ребро жорсткості |  |
| Anaglyph 3D | Анагліфне 3D |  |
| suppressed (a feature) | пригнічена |  |
| pattern instance | копія масиву |  |
| helix, coil | гвинтова лінія, спіраль |  |
| replay (an import's history) | відтворення історії |  |
| counterbore, countersink, counterdrill | циліндричне заглиблення, конічна зенківка, ступінчастий отвір | The counterdrill has a conical floor under its wider cylindrical part. |
| heat-set insert | термовставка з різьбою |  |
| nut pocket | гніздо під гайку |  |
| print bridging (of a hole) | друк перемичкою |  |
| stair run, riser, tread | сходовий марш, підсхідник, проступ |  |
| prime tower (3D print) | вежа продування |  |
| key names | Shift, Ctrl, Alt, Enter | Keep the written key names as on the keyboard. |
| navigation bar, toolbar | панель навігації, панель інструментів |  |
| node, twist (a flexible item laid through the model) | вузол, скручування |  |
| gravity, let hang, keep shape (a hanging cable) | сила тяжіння, залишити підвішеним, зберегти форму | Let It Hang: Залишити підвішеним. |
| setup (CAM) | установ |  |
| operation (CAM) | операція обробки |  |
| toolpath | траєкторія інструмента |  |
| stock (CAM) | заготовка |  |
| work zero, work offset | нуль деталі, зміщення робочих координат |  |
| machine (CNC) | верстат |  |
| tool (CAM) | інструмент |  |
| flute length | довжина різальної частини |  |
| spindle | шпиндель |  |
| feed | подача |  |
| heights, depths (CAM) | висоти, глибини | Clearance Height: Висота безпечного переміщення. Stepover: Бічний крок. |
| entry (CAM) | врізання |  |
| holding tab | перемичка |  |
| acknowledge (a warning) | підтвердити |  |
| toolbar labels | підписи на панелі інструментів | The short ribbon captions include Натиск/тяга, Сер. площ. and Фільтри. |
| Fill Hole, Bridge (Form) | Закрити отвір, Перемичка |  |
| shared miter | спільний зріз на вус | Use зріз на вус for the cut and з’єднання на вус for the joint. |
| rip (sheet metal) | розріз | Corner gap: зазор у куті. |
| layout (toolbars and menus) | компонування |  |
| along sketch lines (Build) | уздовж ліній ескізу |  |
| second direction (sketch pattern) | другий напрямок |  |
| Manage (the tab), other new tabs and groups | Керування |  |
| sheet process | процес обробки листа |  |
| bend allowance, bend deduction | припуск на згин, віднімання на згин |  |
| crease (board) | лінія бігування | Along/across the flutes: уздовж/упоперек гофр. |
| kerf (laser) | ширина різу |  |
| finger joint | зубчасте з’єднання |  |
| glue flap | клапан для склеювання |  |
| die line | контур висікання |  |
| block (sketch) | блок |  |
| Break, Split at Point, Blend Curve (sketch) | Розірвати, Розділити в точці, Спряження кривих |  |
| Extend to Meet (sketch) | Подовжити до перетину |  |
| Sheet Parts (the tab) | Листові деталі | The tab holds sheet metal, board and laser-cut sheet tools. |

### Japanese (ja)

Japanese (mitcad#2655) uses the katakana and kanji terms established in
Japanese CAD and engineering, not word-for-word translations. Its column is
a table of its own, by the same English terms as above. Style:

- Sentences addressed to the user are polite (*desu/masu*): "面を選択してください",
  "変更を保存しますか?". Commands, buttons and menu items are short noun
  phrases or *object + verbal noun* without *suru* ("スケッチを作成", "保存",
  "面をオフセット"). Labels and statuses are nouns.
- A model message that is a lowercase fragment in English is a fragment in
  Japanese too, without a closing "。"; a sentence ends with "。" where the
  English ends with a period. Japanese commas are "、".
- No spaces between Japanese and a placeholder, a Latin word or a number
  (`%1を選択`, `3Dスケッチ`, `STEPファイル`); the spaces inside Latin and
  numeric parts stay (`10 mm`, `Ctrl+S`). Parentheses, colons and
  semicolons are the half-width ones, as the source has them; a trailing
  colon stays `:`, a trailing ellipsis `…`.
- Katakana words keep their long vowel mark (`フィーチャー`, `パラメーター`,
  `ユーザー`, `フォルダー`, `ブラウザー`), as the operating systems write
  them.
- An accelerator follows the text in brackets with the source's letter,
  as Qt's own Japanese catalogue writes it: `&File` is `ファイル(&F)`.
- Japanese has one plural form: a text with `%n` has one, with the number
  (`%n個のボディ`, `%n面`).
- Units, symbols, key names (`Shift`, `Ctrl`, `Alt`, `Enter`, `Esc`), product
  and format names stay as the source writes them; numbers keep the
  source's decimal point.

| English | Japanese (ja) | Note |
|---|---|---|
| design | デザイン | the document; a new design: 新しいデザイン; never モデル, which is an AI's |
| project | プロジェクト | |
| Cloud project, Local project | クラウドプロジェクト, ローカルプロジェクト | |
| version | バージョン | record a version: バージョンを記録; Version History: バージョン履歴 |
| repository | リポジトリ | remote: リモートリポジトリ |
| sync | 同期 | Sync: 同期; a sync: 同期 |
| edit lock | 編集ロック | read-only: 読み取り専用 |
| live updates | ライブ更新 | broker: ブローカー |
| component | コンポーネント | |
| occurrence | オカレンス | not インスタンス or コピー |
| body | ボディ | solid body: ソリッドボディ; surface body: サーフェスボディ; mesh body: メッシュボディ |
| mesh | メッシュ | Convert Mesh: メッシュを変換; Save as Mesh: メッシュとして保存 |
| feature | フィーチャー | the timeline's items; a CAM operation is 加工操作 |
| sketch | スケッチ | Create Sketch: スケッチを作成; Finish Sketch: スケッチを終了 |
| through the bodies (drawn) | ボディ越し | Sketches Through Bodies: ボディ越しのスケッチ; Selection Through Bodies: ボディ越しに選択; Show All Sketches, Hide All Sketches: すべてのスケッチを表示, すべてのスケッチを非表示 |
| 3D sketch | 3Dスケッチ | Create 3D Sketch: 3Dスケッチを作成; Convert to 3D Sketch: 3Dスケッチに変換; 3D Sketch Palette: 3Dスケッチパレット; route: ルート |
| text (sketch) | テキスト | anchor: アンカー; Position X, Y: 位置 X, Y; a text on a path: パス上のテキスト; QR code: QRコード |
| Flex (the tool and what it lays) | Flex | the item: フレックス部品; node: ノード; end of a pipe: パイプ端; twist: ねじれ; bend radius on edge: エッジ曲げ半径; flat side: 平らな側; hose: ホース; wire: ワイヤー; strip: ストリップ |
| relation (3D sketch) | リレーション | Relations: リレーション; In plane: 平面内; Align X: X に整列; Keep Axis, Keep Plane: 軸上に保持, 平面上に保持 |
| On Sketch Plane | スケッチ平面上 | Release from Plane: 平面から解放; Release Plane: 平面を解放 |
| attach, detach (3D sketch) | アタッチ, デタッチ | linked reference: リンクされた参照; source: ソース; Replace Reference: 参照を置換; reference curve: 参照曲線; On Face: 面上 |
| handle (3D sketch) | ハンドル | tangent handle: 接線ハンドル; Pick Normal: 法線を指定 |
| wall (grown from sketch curves) | 壁 | thin walls, ribs, webs: 薄肉壁, リブ, ウェブ; Thin Extrude: 薄肉押し出し |
| profile | プロファイル | |
| curve | 曲線 | |
| line | 線分 | a sketch line; line type, a drawing's line: 線 |
| arc | 円弧 | |
| circle | 円 | |
| rectangle | 長方形 | |
| slot | 長穴 | |
| spline | スプライン | |
| point | 点 | |
| vertex | 頂点 | |
| edge | エッジ | |
| face | 面 | a body's face |
| surface | サーフェス | Surface (tab, group): サーフェス |
| plane | 平面 | construction plane: 構築平面 |
| axis | 軸 | construction axis: 構築軸 |
| construction geometry | 構築ジオメトリ | Construct group: 構築 |
| constraint | 拘束 | fully constrained: 完全拘束; unconstrained: 拘束なし; Auto Constrain: 自動拘束 |
| dimension | 寸法 | Sketch Dimension: スケッチ寸法; to dimension: 寸法を記入 |
| parameter | パラメーター | user parameter: ユーザーパラメーター |
| configuration | コンフィギュレーション | option: オプション; row: 行; rule: ルール; binding: バインド |
| table | テーブル | key column: キー列; parameter column: パラメーター列 |
| extrude | 押し出し | |
| revolve | 回転 | |
| sweep | スイープ | |
| loft | ロフト | |
| fillet | フィレット | |
| chamfer | 面取り | |
| shell | シェル | |
| draft | 抜き勾配 | taper angle: テーパー角度 |
| hole | 穴 | clearance hole: キリ穴; tapped: タップ穴; press fit: 圧入 |
| Normal (a hole's fit, between Fine and Coarse) | 標準 | beside 細かい and 粗い; never 法線, the normal vector (mitcad#5197) |
| thread | ねじ | |
| pattern | パターン | rectangular: 矩形状パターン; circular: 円形状パターン |
| mirror | ミラー | |
| offset | オフセット | Offset Face: 面をオフセット |
| split | 分割 | |
| combine | 結合 | join: 接合; cut: 切り取り; intersect: 交差 |
| assembly | アセンブリ | Assemble group: アセンブル |
| joint | ジョイント | |
| ground, unground (an occurrence) | 固定, 固定解除 | grounded: 固定済み; the render environment's ground: 地面 |
| flexible (an occurrence, a subassembly) | フレキシブル | rigid: リジッド |
| sheet metal | 板金 | flat pattern: 展開; bend: 曲げ |
| drawing | 図面 | |
| view (a drawing's) | ビュー | base view: ベースビュー; projected: 投影ビュー; section: 断面ビュー; detail: 詳細ビュー; break: 破断; parent view: 親ビュー; the 3D view: 3Dビュー |
| orientation cube, view cube | ビューキューブ | its faces: 前, 後, 左, 右, 上, 下 |
| standard view | each a whole text | Front View: 正面; Back View: 背面; Left View, Right View: 左側面, 右側面; Top View, Bottom View: 平面, 底面; Isometric View: 等角図 |
| sheet (a drawing's) | シート | template: テンプレート; title block: 表題欄; scale: 尺度; first/third angle: 第一角法/第三角法 |
| drawing symbols | 記号 | balloon: バルーン; center mark: センターマーク; centerline: 中心線; datum label: データム記号; feature control frame: 幾何公差枠; surface finish: 表面性状; hatching: ハッチング; hole table: 穴テーブル |
| drawing dimensions | 寸法記入 | ordinate: 座標寸法; baseline: 並列寸法; chain: 直列寸法; aligned: 平行寸法 |
| annotation | 注釈 | |
| note | 注記 | |
| geometric tolerance | 幾何公差 | straightness: 真直度; flatness: 平面度; circularity: 真円度; cylindricity: 円筒度; profile of a line, of a surface: 線の輪郭度, 面の輪郭度; parallelism: 平行度; perpendicularity: 直角度; angularity: 傾斜度; concentricity: 同心度; runout: 振れ; datum: データム; fit: はめあい; deviation: 偏差; leader: 引出線 |
| comment | コメント | open: 未解決; resolved: 解決済み; pin: ピン |
| bill of materials | 部品表 | |
| cut list | カットリスト | cut sheet: カットシート |
| stock (cut list) | 素材 | stock length: 定尺; offcut: 端材; kerf: 切り代; running meters: 総延長; grade (timber): 等級; part number: 部品番号 |
| opening (Build) | 開口部 | sill: 窓台; partition: 間仕切り; top plate, bottom plate: 頭つなぎ, 土台 |
| material | 材料 | classes: Metal: 金属; Resin: 樹脂; Wood: 木材 |
| material properties | 材料特性 | Young's modulus: ヤング率; Poisson's ratio: ポアソン比; yield strength: 降伏強さ |
| built-in materials (their names) | 組み込み材料 | Steel: 鋼; Stainless Steel: ステンレス鋼; Cast Iron: 鋳鉄; Aluminum: アルミニウム; Copper: 銅; Brass: 真鍮; Titanium: チタン; ABS Plastic: ABS樹脂; PLA Plastic: PLA樹脂; Nylon: ナイロン; Polycarbonate: ポリカーボネート; Glass: ガラス; Water: 水; Resin - Standard: レジン - 標準; ABS, ASA, PETG, PLA and TPU as they are |
| appearance | 外観 | |
| texture | テクスチャ | base color: ベースカラー; roughness: 粗さ; opacity: 不透明度; emission: 発光 |
| property set | プロパティセット | |
| design policy | デザインポリシー | violation: 違反 |
| timeline | タイムライン | |
| Browser | ブラウザー | the panel; a web browser: Webブラウザー |
| Preferences | 基本設定 | Tools › Preferences: ツール › 基本設定 |
| command | コマンド | |
| command panel | コマンドパネル | float: フロート; dock: ドッキング |
| AI assistant | AIアシスタント | |
| agent | エージェント | |
| chat, conversation | 会話 | New Conversation: 新しい会話; chat history: 会話履歴 |
| model (an AI's) | モデル | never デザイン |
| sign in | サインイン | signed in: サインイン済み |
| space, roles (MitCad Cloud) | スペース | Spaces: スペース; My projects: マイプロジェクト; Shared with you: 自分と共有; roles: Viewer: 閲覧者; Reader: 読者; Commenter: コメント者; Editor: 編集者; Manager: マネージャー; Library Manager: ライブラリマネージャー; Copy to My Projects: マイプロジェクトにコピー |
| API key | APIキー | |
| cache | キャッシュ | |
| formula | 数式 | Formula Editor: 数式エディター |
| expression | 式 | |
| snap | スナップ | |
| preview | プレビュー | |
| pick | 指定 | Pick Normal: 法線を指定 |
| select | 選択 | selection: 選択 |
| navigation | ナビゲーション | pan: パン; orbit: オービット; zoom: ズーム; middle button: 中ボタン; trackpad: トラックパッド; snapshot: スナップショット |
| input bindings | 入力の割り当て | modifier keys: 修飾キー |
| typed (a value) | 入力 | type the radius: 半径を入力 |
| layer (DXF, DWG, 3D print) | レイヤー | layer height: 積層ピッチ |
| root component | ルートコンポーネント | the root's default name, Root: ルート |
| render environment | レンダリング環境 | light: ライト; sun: 太陽; exposure: 露出; samples: サンプル; denoise: ノイズ除去 |
| motion study | モーションスタディ | key: キー; step: ステップ |
| update | 更新 | release: リリース; release notes: リリースノート; channel: チャネル |
| report (to the developers) | レポート | feedback: フィードバック; bug report: バグレポート; Bug, Tweak, Feature: バグ, 改善, 新機能 |
| render | レンダリング | |
| print (3D) | 3Dプリント | slicer: スライサー; print bed: ビルドプレート |
| printer, process (3D print) | プリンター, プロセス | plate: プレート; nozzle: ノズル; filament: フィラメント |
| preset (a slicer's) | プリセット | |
| print (paper) | 印刷 | |
| tolerance | 公差 | a computation's or an import's tolerance: 許容差 |
| export, import | エクスポート, インポート | Export…: エクスポート… |
| stored bodies | 保存されたボディ | base feature: ベースフィーチャー; replay: 再生 |
| recover | 復元 | autosave: 自動保存; discard: 破棄 |
| library | ライブラリ | supplier: サプライヤー |
| Start, Solid, Surface, Sheet Parts, Build | スタート, ソリッド, サーフェス, 板材, 建築 | the tabs |
| 3D Print, Laser, CNC, Manage | 3Dプリント, レーザー, CNC, 管理 | the tabs |
| Create, Modify, Inspect, Insert, Select | 作成, 修正, 検査, 挿入, 選択 | the groups |
| Cancel, OK, Apply, Close | キャンセル, OK, 適用, 閉じる | the buttons |
| member (Build) | 部材 | stud: 間柱; joist: 根太; rafter: 垂木; header: まぐさ |
| connector, fastener | コネクター, 締結部品 | wood screw: 木ねじ; nail: 釘; set screw: 止めねじ |
| miter | 留め | butt: 突き付け |
| gear | 歯車 | module: モジュール; pressure angle: 圧力角; backlash: バックラッシ; profile shift: 転位 |
| pulley, bearing | プーリー, 軸受 | belt: ベルト |
| mortise and tenon | ほぞ穴とほぞ | |
| rail | レール | guide rail: ガイドレール |
| relief (sheet metal) | リリーフ | bend relief: 曲げリリーフ |
| hem | ヘム | |
| K-factor | K係数 | |
| stitch, patch, thicken | ステッチ, パッチ, 厚み付け | |
| boss, rib | ボス, リブ | |
| suppressed (a feature) | 抑制 | |
| pattern instance | インスタンス | not オカレンス |
| helix, coil | ヘリックス, コイル | |
| counterbore, countersink | 座ぐり, 皿穴 | |
| key names | Shift, Ctrl, Alt, Enter | as on the keyboard |
| setup (CAM) | セットアップ | |
| operation (CAM) | 加工操作 | Facing: 正面加工; Contour: 輪郭; Pocket: ポケット; Drill: 穴あけ |
| toolpath | ツールパス | Post Process…: ポスト処理… |
| stock (CAM) | ストック | stock to leave: 削り残し |
| work zero, work offset | ワーク原点, ワーク座標 | |
| machine, tool (CAM) | 工作機械, 工具 | flat end mill: フラットエンドミル; ball end mill: ボールエンドミル; drill: ドリル |
| spindle, feed | 主軸, 送り | coolant: クーラント; plunge feed: 突っ込み送り |
| heights, depths (CAM) | 高さ, 深さ | clearance height: クリアランス高さ; step down: 切込み深さ; stepover: ステップオーバー |
| holding tab | タブ | peck drilling: ペック加工; canned cycle: 固定サイクル |
| acknowledge (a warning) | 確認 | |
| layout | レイアウト | Restore Default Layout: 既定のレイアウトに戻す |
| block (sketch) | ブロック | block instance: ブロックインスタンス; base point: 基点; Explode Block: ブロックを分解 |
| Trim, Extend, Break, Split at Point, Blend Curve | トリム, 延長, ブレーク, 点で分割, ブレンド曲線 | Extend to Meet: 交点まで延長 |
| crease (board) | 罫線 | flute (corrugated board): 段 |
| die line | 抜き型線 | |
| kerf bend | カーフベンド | |
| finger joint | フィンガージョイント | |
| glue flap | のりしろ | |
| main menus | ファイル(&F), 編集(&E), 表示(&V), ツール(&T), ヘルプ(&H) | |
| driven, driving dimension | 従属寸法, 駆動寸法 | |
| explode | 分解 | exploded view: 分解図 |
| box, cylinder, sphere, torus | ボックス, 円柱, 球, トーラス | bounding box: バウンディングボックス |
| pieces (of a split body) | 断片 | |
| interference | 干渉 | wall thickness: 肉厚; Home (the view): ホーム |

### Brazilian Portuguese (pt_BR)

Brazilian Portuguese style (mitcad#2652): Brazil's spelling and terms
(arquivo, tela, salvar, excluir, usuário), never European Portuguese
(ficheiro, ecrã, guardar). Sentence case: "Criar esboço", not "Criar
Esboço". Commands, menu items and buttons in the infinitive ("Salvar",
"Exportar…"), or a noun where English has one (Extrude: Extrusão);
instructions to the user in the imperative of *você* without the pronoun
("Selecione uma face", "Clique para fechar"); a command's description in
the third person ("Cria um esboço em um plano"). A value is put after a
noun that names it ("o recurso %1 não existe"), so no word has to agree
with the value's gender. Plurals have two forms, the singular also for
zero. The model's messages are kept as concise as the English: their file
is close to the size the repository takes (below).

Its column is a table of its own, by the same English terms as above.

| English | Brazilian Portuguese (pt_BR) |
|---|---|
| design | modelo; a new design: novo modelo |
| project | projeto |
| Cloud project, Local project | projeto na nuvem, projeto local |
| version | versão; record a version: registrar uma versão; Version History: Histórico de versões |
| repository | repositório; remote: repositório remoto |
| sync | sincronizar; Sync: Sincronizar; a sync: sincronização |
| edit lock | bloqueio de edição; read-only: somente leitura |
| live updates | atualizações ao vivo; broker: servidor intermediário |
| component | componente |
| occurrence | ocorrência |
| body | corpo; solid body: corpo sólido; surface body: corpo de superfície; mesh body: corpo de malha |
| mesh | malha; Convert Mesh: Converter malha; Save as Mesh: Salvar como malha |
| feature | recurso |
| sketch | esboço; Create Sketch: Criar esboço; Finish Sketch: Concluir esboço |
| through the bodies (drawn) | através dos corpos; Sketches Through Bodies: Esboços através dos corpos; Selection Through Bodies: Seleção através dos corpos; Show All Sketches, Hide All Sketches: Mostrar todos os esboços, Ocultar todos os esboços |
| 3D sketch | esboço 3D; Create 3D Sketch: Criar esboço 3D; Convert to 3D Sketch: Converter em esboço 3D; 3D Sketch Palette: Paleta de esboço 3D; route: rota |
| text (sketch) | texto; anchor: âncora; Position X, Y: Posição X, Y; a text on a path: texto em um caminho; QR code: código QR |
| Flex (the tool and what it lays) | Flex; the item: peça flexível; node: nó; end of a pipe: ponta do tubo; twist: torção; bend radius on edge: raio de dobra de cutelo; flat side: lado plano; hose: mangueira; wire: fio; strip: fita |
| relation (3D sketch) | relação; Relations: Relações; In plane: No plano; in-plane relation, Fix, dimension: relação no plano, fixação no plano, cota no plano; Align X: Alinhar X; Keep Axis, Keep Plane: Manter no eixo, Manter no plano |
| On Sketch Plane | No plano do esboço; Release from Plane: Liberar do plano; Release Plane: Liberar plano |
| attach, detach (3D sketch) | vincular, desvincular; Attach: Vincular; Detach: Desvincular; linked reference: referência vinculada; source: origem; Replace Reference: Substituir referência; reference curve: curva de referência; On Face: Na face |
| handle (3D sketch) | alça; tangent handle: alça tangente; anchor: âncora; Pick Normal: Selecionar normal; seen edge-on: visto de perfil |
| wall (grown from sketch curves) | parede; sketch plane: plano do esboço; Thin Extrude: Extrusão fina |
| profile | perfil |
| curve | curva |
| line | linha |
| arc | arco |
| circle | círculo |
| rectangle | retângulo |
| slot | rasgo |
| spline | spline |
| point | ponto |
| vertex | vértice |
| edge | aresta |
| face | face |
| surface | superfície; Surface group: Superfície |
| plane | plano; construction plane: plano de construção |
| axis | eixo; construction axis: eixo de construção |
| construction geometry | geometria de construção; Construct group: Construção |
| constraint | restrição |
| dimension | cota; Sketch Dimension: Cota de esboço |
| parameter | parâmetro; user parameter: parâmetro do usuário |
| configuration | configuração; option: opção; row: linha; rule: regra; binding: vínculo |
| table | tabela; key column: coluna-chave; parameter column: coluna de parâmetro |
| extrude | extrusão (extrudar) |
| revolve | revolução (revolucionar) |
| sweep | varredura |
| loft | loft |
| fillet | filete (aplicar filete) |
| chamfer | chanfro (chanfrar) |
| shell | casca |
| draft | inclinação; taper angle: ângulo de inclinação |
| hole | furo; clearance hole: furo com folga; tapped: roscado; press fit: ajuste com interferência |
| Normal (a hole's fit, between Fine and Coarse) | Médio, beside Fino and Grosso (never *Normal*, the label of the Normal direction; mitcad#5197) |
| thread | rosca |
| pattern | padrão; rectangular: padrão retangular; circular: padrão circular |
| mirror | espelhamento (espelhar) |
| offset | deslocamento; Offset Face: Deslocar face |
| split | divisão (dividir) |
| combine | combinar; join: unir; cut: cortar |
| assembly | montagem; Assemble group: Montagem |
| joint | junta |
| ground, unground (an occurrence) | fixar, liberar; Ground: Fixar; Unground: Liberar; grounded: fixo; the render environment's ground: solo |
| flexible (an occurrence, a subassembly) | flexível; Flexible: Flexível; rigid: rígido |
| sheet metal | chapa metálica; flat pattern: planificação; bend: dobra |
| drawing | desenho |
| view (a drawing's) | vista; base view: vista base; Flat Pattern View: vista planificada; projected: vista projetada; section: vista em corte; detail: vista de detalhe; break: quebra; parent view: vista de origem; the 3D view: visualização 3D |
| orientation cube | cubo de orientação; its faces: FRENTE, TRÁS, ESQUERDA, DIREITA, SUPERIOR, INFERIOR |
| standard view | vista + direction; Front View: Vista frontal; Back View: Vista posterior; Left View, Right View: Vista lateral esquerda, Vista lateral direita; Top View, Bottom View: Vista superior, Vista inferior; Isometric View: Vista isométrica |
| sheet (a drawing's) | folha; template: template; title block: legenda; scale: escala; first/third angle: 1º diedro/3º diedro |
| drawing symbols | símbolos; balloon: balão; center mark: marca de centro; centerline: linha de centro; datum label: identificador de referência; feature control frame: quadro de tolerância; surface finish: acabamento superficial; hatching: hachura; hole table: tabela de furos |
| drawing dimensions | cotagem; ordinate: cotagem por coordenadas; baseline: cotagem em paralelo; chain: cotagem em série; aligned: alinhada |
| annotation | anotação |
| note | nota |
| geometric tolerance | tolerância geométrica; straightness: retilineidade; flatness: planeza; circularity: circularidade; cylindricity: cilindricidade; profile of a line, of a surface: perfil de linha, perfil de superfície; parallelism: paralelismo; perpendicularity: perpendicularidade; angularity: inclinação; concentricity: concentricidade; runout: batimento; datum: referência; fit: ajuste; deviation: desvio; leader: linha de chamada; characteristic: característica |
| comment | comentário; open: aberto; addressed: tratado; resolved: resolvido; resolution: resolução; retarget: redirecionar; pin: alfinete |
| bill of materials | lista de materiais |
| cut list | lista de corte; cut sheet: plano de corte |
| stock (cut list) | matéria-prima; stock length: comprimento da barra; offcut: sobra; kerf: largura do corte; running meters: metros lineares; grade: classe; finish: acabamento; part number: número da peça |
| opening (Build) | abertura; sill: peitoril; partition: divisória; rough opening: vão bruto; top plate, bottom plate: guia superior, guia inferior |
| material | material; Metal: Metal; Resin: Resina; Wood: Madeira |
| material properties | propriedades do material; material dataset: conjunto de dados de materiais; Young's modulus: módulo de elasticidade; Poisson's ratio: coeficiente de Poisson; yield strength: limite de escoamento; a material's variant: variante |
| built-in materials (their names) | materiais integrados; Steel: Aço; Stainless Steel: Aço inoxidável; Cast Iron: Ferro fundido; Aluminum: Alumínio; Copper: Cobre; Brass: Latão; Titanium: Titânio; ABS Plastic: Plástico ABS; PLA Plastic: Plástico PLA; Nylon: Náilon; Polycarbonate: Policarbonato; Glass: Vidro; Water: Água; Resin - Standard: Resina - padrão; PA (Nylon): PA (náilon) |
| appearance | aparência |
| texture | textura; base color: cor base; roughness: rugosidade; opacity: opacidade; emission: emissão |
| property set | conjunto de propriedades; property type: tipo de propriedade |
| design policy | política do modelo; violation: violação; sketch attachment: fixação dos esboços |
| timeline | linha do tempo |
| Browser | Navegador |
| Preferences | Preferências |
| command | comando |
| command panel | painel de comando; float the panel: desancorar o painel; dock it: ancorar o painel |
| AI assistant | assistente de IA; AI Assistants: Assistentes de IA |
| agent | agente; custom agent: agente personalizado; custom command: comando personalizado |
| chat, conversation | conversa; New Conversation: Nova conversa; chat history: histórico de conversas |
| model (an AI's) | modelo de IA; never modelo alone, which is a design |
| sign in | entrar; sign-in: login; signed in: conectado |
| space, roles (MitCad Cloud) | espaço; Spaces: Espaços; My projects: Meus projetos; Shared with you: Compartilhados com você; roles: Viewer: Visualizador; Reader: Leitor; Commenter: Comentarista; Editor: Editor; Manager: Gerente; Library Manager: Gerenciador de bibliotecas; Copy to My Projects: Copiar para Meus projetos |
| API key | chave de API |
| configuration (an assistant's) | configuração do assistente |
| extension (an assistant's) | extensão |
| listener | ouvinte |
| cache | cache; memory cache: cache de memória; disk cache: cache em disco |
| formula | fórmula; Formula Editor: Editor de fórmulas; formula template: template de fórmula |
| expression | expressão |
| parent (component) | componente pai |
| body transfer | transferência de corpos |
| hybrid assembly | montagem híbrida |
| snap | encaixar; snapped: encaixado |
| preview | pré-visualização |
| pick | selecionar |
| select | selecionar; selection: seleção |
| navigation | navegação; pan: panorâmica; orbit: órbita; zoom: zoom; left, middle, right drag: arrastar com o botão esquerdo, do meio, direito; middle button: botão do meio; trackpad: trackpad; snapshot: instantâneo |
| input bindings | atribuições de entrada; navigation bindings: atribuições de navegação; modifier keys: teclas modificadoras; a configuration's binding: vínculo |
| typed (a value) | digitado; a typed value: valor digitado; type the radius: digite o raio |
| exit code, exit status | código de saída |
| web viewer (a project's) | visualizador web; Update Web Viewer: Atualizar visualizador web |
| layer (DXF, DWG, 3D print) | camada; layer height: altura de camada |
| view cube, orientation cube | cubo de orientação; its faces: FRENTE, TRÁS, ESQUERDA, DIREITA, SUPERIOR, INFERIOR |
| root component | componente raiz; Root: Raiz |
| render environment | ambiente de renderização; light: luz; point, spot, area light: luz pontual, luz spot, luz de área; sun: sol; ground: solo; exposure: exposição; samples: amostras; denoise: redução de ruído; scene: cena; render worker: processo de renderização |
| motion study | estudo de movimento; key: quadro-chave; step: passo |
| update | atualização; release: lançamento; pre-release: pré-lançamento; release notes: notas de lançamento; channel: canal |
| report (to the developers) | relatório; feedback: feedback; bug report: relatório de erro; Bug, Tweak, Feature: Erro, Ajuste, Nova função; issue form: formulário de relato; debug log: log de depuração |
| render | renderizar |
| print (3D) | impressão 3D; slicer: fatiador; print bed: mesa de impressão |
| printer, process (3D print) | impressora, processo; plate: placa; print value: valor de impressão; nozzle: bico; filament: filamento; purge volumes: volumes de purga |
| preset (a slicer's) | predefinição; filament preset: predefinição de filamento; variant: variante; built-in: integrada; My library: Minha biblioteca |
| print (paper) | imprimir; page: página; fit to page: ajustar à página; portrait/landscape: retrato/paisagem |
| tolerance | tolerância |
| export | exportar; Export…: Exportar…; import: importar |
| stored bodies | corpos armazenados; base feature: recurso base; replay: reproduzir |
| recover | recuperar; autosave: salvamento automático; discard: descartar |
| library | biblioteca; library component: componente de biblioteca; supplier: fornecedor |
| Start, Solid, Build, Make | Início, Sólido, Construção, Fabricação |
| 3D Print, Laser, CNC | Impressão 3D, Laser, CNC; Slice: Fatiar; Printers: Impressoras; Prepare: Preparar; Setup: Setup; 2D Milling: Fresamento 2D; 3D Milling: Fresamento 3D; Turning: Torneamento; Toolpath: Percurso |
| Create, Modify, Inspect, Insert, Select | Criar, Modificar, Inspecionar, Inserir, Selecionar |
| Auto | Auto; Auto (%1) |
| Cancel | Cancelar |
| member (Build) | peça estrutural; timber: madeira serrada; stud: montante; plate: guia; joist: barrote; rafter: caibro; header: verga; trimmer: montante de reforço |
| connector | conector; junction: junção |
| fastener | fixador; wood screw: parafuso para madeira; nail: prego; set screw: parafuso sem cabeça |
| miter | meia-esquadria; butt: junta de topo |
| frame (coordinates) | referencial; mount frame: referencial de montagem |
| joint motion | rotação, deslizamento; Turn Z: Rotação Z; Slide Z: Deslizamento Z; rest: valor de repouso |
| driver, follower | acionador, seguidor |
| Machine Elements | Elementos de máquinas |
| gear | engrenagem; module: módulo; pressure angle: ângulo de pressão; mesh: engrenamento; backlash: folga entre dentes; profile shift: deslocamento de perfil |
| pulley | polia; belt: correia; travel: curso |
| bearing | rolamento; rolling element: elemento rolante |
| bore, hub, keyway | furo do eixo, cubo, rasgo de chaveta |
| mortise and tenon | encaixe e espiga; the command: Junta de espiga |
| equal spacing | espaçamento igual |
| rail | trilho; guide rail: trilho guia |
| section (loft) | seção |
| relief (sheet metal) | alívio; bend relief: alívio de dobra |
| hem | bainha |
| K-factor | fator K |
| stitch, unstitch | costurar, descosturar |
| patch | remendo |
| thicken | espessar |
| boss, rib (plastic) | ressalto, nervura |
| Anaglyph 3D | Anáglifo 3D; stereo depth: profundidade estéreo; convergence: convergência |
| suppressed (a feature) | suprimido |
| pattern instance | cópia; not ocorrência, an occurrence |
| helix, coil | hélice; coil: espiral |
| replay (an import's history) | reprodução; translated: convertido; not translated: não convertido; decoded: decodificado |
| counterbore, countersink, counterdrill | rebaixo, escareado, contrafuro |
| heat-set insert | inserto roscado a quente; its hole: furo do inserto |
| nut pocket | alojamento de porca; width across flats: medida entre faces |
| print bridging (of a hole) | ponte de impressão; bridged: com ponte |
| stair run, riser, tread | lance, espelho, piso; landing: patamar |
| prime tower (3D print) | torre de purga; brim: borda; skirt: saia; raft: base; ironing: alisamento; retraction: retração |
| key names | Shift, Ctrl, Alt, Enter |
| navigation bar, toolbar | barra de navegação, barra de ferramentas; Pin to Navigation Bar: Fixar na barra de navegação; Unpin from Navigation Bar: Desafixar da barra de navegação; Pin to Toolbar: Fixar na barra de ferramentas |
| node, twist (a flexible item laid through the model) | nó, torção; Delete Node: Excluir nó; Set Twist: Definir torção; Reset Twist: Redefinir torção; tightest bend: dobra mais fechada; to route: rotear; an end: ponta |
| gravity, let hang, keep shape (a hanging cable) | gravidade, deixar pender, manter a forma; Let It Hang: Deixar pender; Gravity: Gravidade; Direction From: Direção a partir de; Clear Gravity: Remover gravidade; Damping: Amortecimento; Ends: Pontas; Start Pinned: Início fixo; End Pinned: Fim fixo; pinned: fixo (pin: fixar); let go: soltar; hangs free: pende livre; settle, rest: acomodar-se, em repouso; pulled tight: esticado; fixed length: comprimento fixo; slack: frouxo |
| setup (CAM) | setup; New Setup: Novo setup; never configuração, which is a configuration |
| operation (CAM) | operação; Facing: Faceamento; Contour: Contorno; Pocket: Bolsão; Drill: Furação; Adaptive Clearing: Desbaste adaptativo; Rest Machining: Usinagem de material restante; contour in a sentence: usinagem de contorno |
| toolpath | percurso da ferramenta; Generate: Gerar; Simulate: Simular; Post Process…: Pós-processar…; the program: programa |
| stock (CAM) | bruto; stock body: corpo do bruto; margin: margem; stock to leave: sobremetal |
| work zero, work offset | zero-peça, deslocamento de trabalho; probe the work zero: apalpar o zero-peça; G54–G59 as they are |
| machine (CNC) | máquina; controller: comando; travel: curso; tool changer: trocador de ferramentas; router: router; rapid: avanço rápido; machine library: biblioteca de máquinas |
| tool (CAM) | ferramenta; flat end mill: fresa de topo reto; ball end mill: fresa esférica; bull nose end mill: fresa toroidal; drill: broca; chamfer mill: fresa de chanfro; engraving cutter: fresa de gravação; cutter: fresa; tool library: biblioteca de ferramentas |
| flute length | comprimento de corte; flutes: arestas de corte; stick-out: balanço; corner radius: raio de canto; point angle: ângulo de ponta; shank: haste; holder: porta-ferramenta; collet: pinça; collet nut: porca da pinça |
| spindle | eixo-árvore; spindle speed: rotação do eixo-árvore; coolant: refrigeração; flood: refrigeração abundante; mist: névoa; air blast: jato de ar |
| feed | avanço; plunge feed: avanço de mergulho; feeds and speeds: avanços e velocidades; climb, conventional: concordante, discordante |
| heights, depths (CAM) | alturas, profundidades; clearance height: altura de afastamento; retract height: altura de retração; safe height: altura segura; step down: passo vertical; stepover: passo lateral |
| entry (CAM) | entrada; plunge: mergulho; ramp: rampa; helix: hélice; lead in and out: entrada e saída; engagement: engajamento |
| holding tab | aba de fixação; peck drilling: furação com quebra-cavaco; canned cycle: ciclo fixo |
| acknowledge (a warning) | confirmar; Acknowledge Warning: Confirmar aviso; Acknowledge All Warnings: Confirmar todos os avisos; acknowledged: confirmado; Show Again: Mostrar novamente |
| toolbar labels | rótulos da barra de ferramentas; Icons only: Somente ícones; Labels under icons: Rótulos sob os ícones; Sketch: Esboço; Section: Corte; Press Pull: Arrastar; Selection Filters: Filtros |
| Fill Hole, Bridge (Form) | Preencher abertura, Ponte; an opening of the cage: abertura; quads: quadriláteros; segments: segmentos; whole openings: aberturas inteiras |
| shared miter | meia-esquadria compartilhada; Miter Shared: Compartilhada; the component an end meets: componente encontrado; Meets end %1 of %2: Encontra a ponta %1 de %2; Leans: Inclinação |
| rip (sheet metal) | separação (separar); Rip Edges: Arestas de separação; Bend Edges: Arestas de dobra; corner gap: folga de canto; Convert to Sheet Metal: Converter em chapa metálica |
| layout (toolbars and menus) | layout; default layout: layout padrão; Restore Default Layout: Restaurar layout padrão; Move to Group: Mover para o grupo; Also Show in Group: Mostrar também no grupo |
| along sketch lines (Build) | ao longo das linhas do esboço; Chain: Cadeia; Place along sketch lines: Posicionar ao longo das linhas do esboço; edge frame: referencial de aresta; left square: deixadas em esquadro |
| second direction (sketch pattern) | segunda direção; Direction 2: Direção 2; At Right Angles: Em ângulo reto; As Stored: Como armazenado |
| Manage (the tab), other new tabs and groups | Gerenciar; Parameters: Parâmetros; Configurations: Configurações; Rules: Regras; Design: Modelo; Curves: Curvas; Joinery: Marcenaria; Project / Intersect: Projetar / interseção; Customize Toolbar…: Personalizar barra de ferramentas…; Reset Toolbar: Redefinir barra de ferramentas; Recompute All: Recalcular tudo |
| sheet process | processo de chapa; Metal: Metal; Board: Papelão (cardboard, corrugated board, fluted plastic sheet: papelão, papelão ondulado, chapa plástica alveolar; folding carton: cartão dobrável; corrugated polypropylene: polipropileno alveolar); Laser Sheet: Chapa a laser; plate: chapa |
| bend allowance, bend deduction | compensação de dobra, dedução de dobra; Allowance: Cálculo da planificação; per 90°: por 90° |
| crease (board) | vinco; to crease: vincar; creasing, crease line: vincagem, linha de vinco; Crease Table: Tabela de vincos; Crease Deduction: Dedução de vinco; flute: onda, tipo de onda; along/across the flutes: no sentido das ondas/transversal às ondas; blank: blank |
| kerf (laser) | largura de corte; kerf bend: dobra por cortes (dobradiça viva); slit: fenda; Slit Lattice: Padrão de fendas; Row Pitch: Passo das fileiras |
| finger joint | junta de dedos; finger: dedo; End Margin: Margem final; T-nut slot: rasgo para porca T; Mating Plate: Chapa de encaixe; Flat Pack: Montagem plana |
| glue flap | aba de cola; Taper: Afunilamento; End Inset: Recuo da extremidade; Standard Box: Caixa padrão |
| die line | faca; Export Die Line…: Exportar faca…; cut and crease lines: linhas de corte e vinco; engrave: gravação; score: meio-corte; nest: aninhar |
| block (sketch) | bloco; block instance: instância de bloco (not ocorrência, not cópia); base point: ponto base; Create Block: Criar bloco; Insert Block: Inserir bloco; Explode Block: Explodir bloco; Edit Block: Editar bloco; Finish Block: Concluir bloco; Cancel Block: Cancelar bloco; Sketch Blocks: Blocos de esboço |
| Break, Split at Point, Blend Curve (sketch) | Quebrar, Dividir no ponto, Curva de concordância; Trim: Aparar; break (the drawing view's): quebra |
| Extend to Meet (sketch) | Estender até encontrar; Extend: Estender; not Unir, which is the body Join |
| Sheet Parts (the tab) | Peças de chapa; sheet metal stays chapa metálica; Convert to Sheet Metal: Converter em chapa metálica |

### Spanish (es)

Spanish (mitcad#2654) is neutral international Spanish, not a regional
variant: where Spain and Latin America differ and a neutral term exists,
the neutral one. Its column is a table of its own, by the same English
terms as above. Style:

- The user is addressed as *usted* ("Seleccione una cara", "¿Desea guardar
  los cambios?"); commands, buttons and menu items are infinitives ("Crear
  boceto", "Guardar", "Desfasar cara"); hints and tooltips say the result
  first ("Haga clic en el primer punto para cerrar").
- Sentence case, no English title case ("Create New Sketch" is "Crear
  nuevo boceto"). Questions and exclamations open with `¿` and `¡`.
- Numbers keep the decimal point the source writes, units and symbols stay
  (`mm`, `°`, `mm/min`, `rpm`).
- A model message that starts lowercase stays lowercase; English "a"/"an"
  before a kind takes the Spanish article of its gender ("a face does not
  exist" is "no existe una cara").

| English | Spanish (es) | Note |
|---|---|---|
| design | diseño | the document; a new design: nuevo diseño; never modelo, which is an AI's |
| project | proyecto | |
| Cloud project, Local project | proyecto en la nube, proyecto local | |
| version | versión | record a version: registrar una versión; Version History: Historial de versiones |
| repository | repositorio | remote: repositorio remoto |
| sync | sincronizar | Sync: Sincronizar; a sync: sincronización |
| edit lock | bloqueo de edición | read-only: solo lectura |
| live updates | actualizaciones en vivo | broker: intermediario |
| component | componente | |
| occurrence | ocurrencia | not instancia or copia |
| body | cuerpo | solid body: cuerpo sólido; surface body: cuerpo de superficie; mesh body: cuerpo de malla |
| mesh | malla | Convert Mesh: Convertir malla; Save as Mesh: Guardar como malla |
| feature | operación | the timeline's items; a CAM operation is operación de mecanizado where both could be meant |
| sketch | boceto | Create Sketch: Crear boceto; Finish Sketch: Terminar boceto |
| through the bodies (drawn) | a través de los cuerpos | Sketches Through Bodies: Bocetos a través de los cuerpos; Selection Through Bodies: Selección a través de los cuerpos; Show All Sketches, Hide All Sketches: Mostrar todos los bocetos, Ocultar todos los bocetos |
| 3D sketch | boceto 3D | Create 3D Sketch: Crear boceto 3D; Convert to 3D Sketch: Convertir en boceto 3D; 3D Sketch Palette: Paleta de boceto 3D; route: ruta |
| text (sketch) | texto | anchor: anclaje; Position X, Y: Posición X, Y; a text on a path: texto sobre trayecto; QR code: código QR |
| Flex (the tool and what it lays) | Flex | the item: pieza flexible (pieza after the first mention); node: nodo; end of a pipe: extremo del tubo; twist: torsión; bend radius on edge: radio de curvatura sobre el canto; flat side: cara plana; hose: manguera; wire: cable; strip: cinta |
| relation (3D sketch) | relación | Relations: Relaciones; In plane: En el plano; in-plane relation, Fix, dimension: relación en plano, fijación en plano, cota en plano; Align X: Alinear X; Keep Axis, Keep Plane: Mantener en eje, Mantener en plano |
| On Sketch Plane | En plano de boceto | Release from Plane: Liberar del plano; Release Plane: Liberar plano |
| attach, detach (3D sketch) | vincular, desvincular | Attach: Vincular; Detach: Desvincular; linked reference: referencia vinculada; source: origen; Replace Reference: Reemplazar referencia; reference curve: curva de referencia; On Face: En cara |
| handle (3D sketch) | tirador | tangent handle: tirador de tangente; anchor: anclaje; Pick Normal: Designar normal; seen edge-on: visto de canto |
| wall (grown from sketch curves) | pared | thin walls, ribs, webs: paredes delgadas, nervios, almas; sketch plane: plano de boceto; Thin Extrude: Extrusión delgada |
| profile | perfil | |
| curve | curva | |
| line | línea | |
| arc | arco | |
| circle | círculo | |
| rectangle | rectángulo | |
| slot | ranura | |
| spline | spline | |
| point | punto | |
| vertex | vértice | |
| edge | arista | |
| face | cara | a body's face |
| surface | superficie | Surface group: Superficie |
| plane | plano | construction plane: plano de construcción |
| axis | eje | construction axis: eje de construcción |
| construction geometry | geometría de construcción | Construct group: Construcción |
| constraint | restricción | |
| dimension | cota | Sketch Dimension: Cota de boceto; to dimension: acotar |
| parameter | parámetro | user parameter: parámetro de usuario |
| configuration | configuración | option: opción; row: fila; rule: regla; binding: vínculo (a configuration's only; input bindings are asignaciones) |
| table | tabla | key column: columna clave; parameter column: columna de parámetro |
| extrude | extrusión (extruir) | |
| revolve | revolución (revolucionar) | |
| sweep | barrido | |
| loft | recubrimiento | |
| fillet | redondeo (redondear) | |
| chamfer | chaflán (achaflanar) | |
| shell | vaciado | |
| draft | desmoldeo | taper angle: ángulo de desmoldeo |
| hole | agujero | clearance hole: agujero pasante; tapped: roscado; press fit: ajuste a presión |
| Normal (a hole's fit, between Fine and Coarse) | Medio | beside Fino and Grueso; never *Normal*, the label of the Normal direction (mitcad#5197) |
| thread | rosca | |
| pattern | patrón | rectangular: patrón rectangular; circular: patrón circular |
| mirror | simetría | the command: Simetría; to mirror: reflejar |
| offset | desfase | Offset Face: Desfasar cara |
| split | dividir (división) | |
| combine | combinar | join: unir; cut: cortar; intersect: intersecar |
| assembly | ensamblaje | Assemble group: Ensamblar |
| joint | unión | |
| ground, unground (an occurrence) | fijar, liberar | Ground: Fijar; Unground: Liberar; grounded: fijo; the render environment's ground: suelo |
| flexible (an occurrence, a subassembly) | flexible | Flexible: Flexible; rigid: rígido |
| sheet metal | chapa | flat pattern: desarrollo; bend: pliegue |
| drawing | dibujo | |
| view (a drawing's) | vista | base view: vista base; Flat Pattern View: vista de desarrollo; projected: vista proyectada; section: vista de sección; detail: vista de detalle; break: rotura; parent view: vista principal; the 3D view: vista 3D |
| orientation cube | cubo de orientación | its faces, in capitals: FRONTAL, POSTERIOR, IZQUIERDA, DERECHA, SUPERIOR, INFERIOR |
| standard view | vista + direction | Front View: Vista frontal; Back View: Vista posterior; Left View, Right View: Vista izquierda, Vista derecha; Top View, Bottom View: Vista superior, Vista inferior; Isometric View: Vista isométrica; each a whole text |
| sheet (a drawing's) | hoja | template: plantilla; title block: cuadro de rotulación; scale: escala; first/third angle: primer/tercer diedro |
| drawing symbols | símbolos | balloon: globo; center mark: marca de centro; centerline: línea de centro; datum label: identificador de referencia; feature control frame: marco de control de tolerancia; surface finish: acabado superficial; hatching: rayado; hole table: tabla de agujeros |
| drawing dimensions | acotación | ordinate: cotas por coordenadas; baseline: cotas desde línea base; chain: cotas en cadena; aligned: alineada |
| annotation | anotación | |
| note | nota | |
| geometric tolerance | tolerancia geométrica | straightness: rectitud; flatness: planitud; circularity: circularidad; cylindricity: cilindricidad; profile of a line, of a surface: perfil de una línea, de una superficie; parallelism: paralelismo; perpendicularity: perpendicularidad; angularity: inclinación; concentricity: concentricidad; runout: oscilación; datum: referencia; fit: ajuste; deviation: desviación; leader: directriz; characteristic: característica |
| comment | comentario | open: abierto; addressed (by an agent): atendido; resolved: resuelto; resolution: resolución; retarget: reasignar; pin: chincheta |
| bill of materials | lista de materiales | |
| cut list | lista de cortes | cut sheet: hoja de cortes |
| stock (cut list) | material en bruto | stock length: longitud de barra; offcut: retal; kerf: ancho de corte; running meters: metros lineales; grade (timber): clase resistente; finish: acabado; part number: número de pieza |
| opening (Build) | abertura | sill: alféizar; partition: tabique; rough opening: hueco de obra; top plate, bottom plate: solera superior, solera inferior |
| material | material | classes: Metal: metal; Resin: resina; Wood: madera |
| material properties | propiedades del material | material dataset: conjunto de datos de materiales; Young's modulus: módulo de Young; Poisson's ratio: coeficiente de Poisson; yield strength: límite elástico; a material's variant: variante |
| built-in materials (their names) | materiales integrados | Steel: Acero; Stainless Steel: Acero inoxidable; Cast Iron: Hierro fundido; Aluminum: Aluminio; Copper: Cobre; Brass: Latón; Titanium: Titanio; ABS Plastic: Plástico ABS; PLA Plastic: Plástico PLA; Nylon: Nailon; Polycarbonate: Policarbonato; Glass: Vidrio; Water: Agua; Resin - Standard: Resina - estándar; PA (Nylon): PA (nailon); ABS, ASA, PETG, PLA and TPU as they are |
| appearance | apariencia | |
| texture | textura | base color: color base; roughness: rugosidad; opacity: opacidad; emission: emisión |
| property set | conjunto de propiedades | property type: tipo de propiedad |
| design policy | política de diseño | violation: infracción; sketch attachment: fijación de bocetos |
| timeline | línea de tiempo | |
| Browser | Navegador | the panel; a web browser: navegador web |
| Preferences | Preferencias | |
| command | comando | |
| command panel | panel de comando | float the panel: desacoplar el panel; dock it: acoplar el panel |
| AI assistant | asistente de IA | AI Assistants (Preferences page): Asistentes de IA |
| agent | agente | custom agent: agente personalizado; custom command: comando personalizado |
| chat, conversation | conversación | New Conversation: Nueva conversación; chat history: historial de conversaciones |
| model (an AI's) | modelo | never diseño |
| sign in | iniciar sesión | sign-in: inicio de sesión; signed in: con sesión iniciada |
| space, roles (MitCad Cloud) | espacio | Spaces: Espacios; My projects: Mis proyectos; Shared with you: Compartido con usted; roles: Viewer: Visualizador; Reader: Lector; Commenter: Comentarista; Editor: Editor; Manager: Gestor; Library Manager: Gestor de bibliotecas; Copy to My Projects: Copiar a mis proyectos |
| API key | clave de API | |
| configuration (an assistant's) | configuración | |
| extension (an assistant's) | extensión | |
| listener | servicio de escucha | MitCad's listener for assistants |
| cache | caché | memory cache: caché en memoria; disk cache: caché en disco |
| formula | fórmula | Formula Editor: Editor de fórmulas; formula template: plantilla de fórmula |
| expression | expresión | |
| parent (component) | componente principal | |
| body transfer | transferencia de cuerpos | |
| hybrid assembly | ensamblaje híbrido | |
| snap | ajustar | snapped: ajustado |
| preview | vista previa | |
| pick | designar | Pick Normal: Designar normal |
| select | seleccionar | selection: selección |
| navigation | navegación | pan: encuadre; orbit: órbita; zoom: zoom; left, middle, right drag: arrastre izquierdo, central, derecho; middle button: botón central; trackpad: panel táctil; snapshot: instantánea |
| input bindings | asignaciones de entrada | navigation bindings: asignaciones de navegación; modifier keys: teclas modificadoras; a configuration's binding: vínculo |
| typed (a value) | introducido | a typed value: valor introducido; type the radius: escriba el radio |
| exit code, exit status | código de salida | |
| web viewer (a project's) | visor web | Update Web Viewer: Actualizar visor web |
| layer (DXF, DWG, 3D print) | capa | never plano; layer height: altura de capa |
| view cube, orientation cube | cubo de orientación | |
| root component | componente raíz | the root's default name, Root: Raíz |
| render environment | entorno de renderizado | light: luz; point, spot, area light: luz puntual, foco, luz de área; sun: sol; ground: suelo; exposure: exposición; samples: muestras; denoise: eliminación de ruido; scene: escena; render worker: proceso de renderizado |
| motion study | estudio de movimiento | key: clave; step: paso |
| update | actualización | release: versión publicada; pre-release: versión preliminar; release notes: notas de la versión; channel: canal |
| report (to the developers) | informe | feedback: comentarios; bug report: informe de error; the kinds Bug, Tweak, Feature: Error, Ajuste, Función nueva; issue form: formulario de incidencia; debug log: registro de depuración |
| render | renderizar | |
| print (3D) | impresión 3D | slicer: laminador; print bed: cama de impresión |
| printer, process (3D print) | impresora, proceso | plate: placa; print value: valor de impresión; nozzle: boquilla; filament: filamento; purge volumes: volúmenes de purga |
| preset (a slicer's) | preajuste | filament preset: preajuste de filamento; variant: variante; built-in: integrado; My library: Mi biblioteca |
| print (paper) | imprimir | page: página; fit to page: ajustar a la página; portrait/landscape: vertical/horizontal |
| tolerance | tolerancia | |
| export | exportar | Export…: Exportar…; import: importar |
| stored bodies | cuerpos almacenados | an imported file's; base feature: operación base; replay: reproducir |
| recover | recuperar | autosave: guardado automático; discard: descartar |
| library | biblioteca | library component: componente de biblioteca; supplier: proveedor |
| Start, Solid, Build, Make | Inicio, Sólido, Construir, Fabricar | the tabs |
| 3D Print, Laser, CNC | Impresión 3D, Láser, CNC | the Make tabs; groups Slice: Laminar; Printers: Impresoras; Prepare: Preparar; Setup: Montaje; 2D Milling: Fresado 2D; 3D Milling: Fresado 3D; Turning: Torneado; Toolpath: Trayectoria |
| Create, Modify, Inspect, Insert, Select | Crear, Modificar, Inspeccionar, Insertar, Seleccionar | the groups |
| Auto | Auto | an input's automatic value: Auto (%1) |
| Cancel | Cancelar | every Cancel button |
| member (Build) | elemento estructural | timber: madera; stud: montante; plate: solera; joist: vigueta; rafter: cabio; header: dintel; trimmer: jamba |
| connector | conector | junction: punto de conexión |
| fastener | elemento de fijación | wood screw: tornillo para madera; nail: clavo; set screw: prisionero |
| miter | inglete | butt: unión a tope |
| frame (coordinates) | marco | mount frame: marco de montaje |
| joint motion | giro, deslizamiento | Turn Z: Giro Z; Slide Z: Deslizamiento Z; rest: valor de reposo |
| driver, follower | impulsor, seguidor | |
| Machine Elements | Elementos de máquinas | gears, pulleys and bearings |
| gear | engranaje | module: módulo; pressure angle: ángulo de presión; mesh (gears): engrane; backlash: juego entre dientes; profile shift: desplazamiento de perfil |
| pulley | polea | belt: correa; travel: recorrido |
| bearing | rodamiento | rolling element: elemento rodante |
| bore, hub, keyway | agujero del eje, cubo, chavetero | |
| mortise and tenon | caja y espiga | the command: Caja y espiga |
| equal spacing | espaciado uniforme | |
| rail | carril | guide rail: carril guía |
| section (loft) | sección | |
| relief (sheet metal) | desahogo | bend relief: desahogo de pliegue |
| hem | dobladillo | |
| K-factor | factor K | |
| stitch, unstitch | coser, descoser | |
| patch | parche | |
| thicken | engrosar | |
| boss, rib (plastic) | saliente, nervio | |
| Anaglyph 3D | Anaglifo 3D | stereo depth: profundidad estéreo; convergence: convergencia |
| suppressed (a feature) | suprimido | |
| pattern instance | copia | not ocurrencia, an occurrence |
| helix, coil | hélice | |
| replay (an import's history) | reproducción | translated (an imported item): convertido; not translated: no se convierte; decoded: decodificado |
| counterbore, countersink, counterdrill | escariado, avellanado, contrataladrado | |
| heat-set insert | inserto térmico | its hole: agujero del inserto |
| nut pocket | alojamiento de tuerca | width across flats: entrecaras |
| print bridging (of a hole) | puenteo | bridged: con puente |
| stair run, riser, tread | tramo, contrahuella, huella | landing: descanso |
| prime tower (3D print) | torre de purga | brim: borde; skirt: falda; raft: balsa; ironing: alisado; retraction: retracción |
| key names | Shift, Ctrl, Alt, Enter | as on the keyboard, never translated (not Mayús) |
| navigation bar, toolbar | barra de navegación, barra de herramientas | Pin to Navigation Bar: Anclar a la barra de navegación; Unpin from Navigation Bar: Desanclar de la barra de navegación; Pin to Toolbar: Anclar a la barra de herramientas |
| node, twist (a flexible item laid through the model) | nodo, torsión | Delete Node: Eliminar nodo; Set Twist: Definir torsión; Reset Twist: Restablecer torsión; tightest bend: curvatura más cerrada; to route: trazar; an end: extremo |
| gravity, let hang, keep shape (a hanging cable) | gravedad, dejar colgar, mantener la forma | Let It Hang: Dejar colgar (Gravity: Gravedad; Direction From: Dirección desde; Clear Gravity: Quitar gravedad; Damping: Amortiguación; Ends: Extremos; Start Pinned: Inicio fijado; End Pinned: Final fijado); pinned: fijado (pin: fijar); let go: soltar; hangs free: cuelga libre; settle, rest: asentarse, en reposo; pulled tight: tenso; fixed length: longitud fija; slack: holgado |
| setup (CAM) | montaje | New Setup: Nuevo montaje; never configuración, which is a setting or a design's configuration |
| operation (CAM) | operación de mecanizado | Facing: Planeado; Contour: Contorno; Pocket: Cajera; Drill: Taladrado; Adaptive Clearing: Desbaste adaptativo; Rest Machining: Mecanizado de material restante |
| toolpath | trayectoria | Generate: Generar; Simulate: Simular; Post Process…: Posprocesar…; the program: programa |
| stock (CAM) | material en bruto | stock body: cuerpo en bruto; margin: margen; stock to leave: material a dejar |
| work zero, work offset | cero pieza, origen de trabajo | probe the work zero: palpar el cero pieza; G54–G59 as they are |
| machine (CNC) | máquina | controller: control; travel: recorrido; tool changer: cambiador de herramientas; router: router CNC; rapid: movimiento rápido; machine library: biblioteca de máquinas |
| tool (CAM) | herramienta | flat end mill: fresa plana; ball end mill: fresa esférica; bull nose end mill: fresa tórica; drill: broca; chamfer mill: fresa de chaflanar; engraving cutter: fresa de grabado; cutter: fresa; tool library: biblioteca de herramientas |
| flute length | longitud de corte | flutes: filos; stick-out: voladizo; corner radius: radio de esquina; point angle: ángulo de punta; shank: mango; holder: portaherramientas; collet: pinza; collet nut: tuerca de pinza |
| spindle | husillo | spindle speed: velocidad del husillo; coolant: refrigerante; flood: refrigeración por inundación; mist: niebla; air blast: soplado de aire |
| feed | avance | plunge feed: avance de penetración; feeds and speeds: avances y velocidades; climb, conventional: en concordancia, en oposición |
| heights, depths (CAM) | alturas, profundidades | clearance height: altura de despeje; retract height: altura de retracción; safe height: altura de seguridad; step down: paso vertical; stepover: paso lateral |
| entry (CAM) | entrada | plunge: penetración; ramp: rampa; helix: hélice; lead in and out: entrada y salida; engagement: ángulo de contacto |
| holding tab | puente de sujeción | peck drilling: taladrado por picoteo; canned cycle: ciclo fijo |
| acknowledge (a warning) | confirmar | Acknowledge Warning: Confirmar advertencia; Acknowledge All Warnings: Confirmar todas las advertencias; acknowledged: confirmado; Show Again: Volver a mostrar |
| toolbar labels | etiquetas de la barra de herramientas | Icons only: Solo iconos; Labels under icons: Etiquetas bajo los iconos; the buttons' short labels (the context `RibbonLabel`): Sketch: Boceto; Section: Sección |
| Fill Hole, Bridge (Form) | Rellenar hueco, Puente | an opening of the cage: abertura; quads: cuadriláteros; segments: segmentos; whole openings: aberturas completas |
| shared miter | inglete compartido | Miter Shared: Compartido; Meets end %1 of %2: Llega al extremo %1 de %2; Leans: Inclinación |
| rip (sheet metal) | rasgado (rasgar) | Rip Edges: Aristas de rasgado; Bend Edges: Aristas de pliegue; corner gap: separación de esquina; Convert to Sheet Metal: Convertir en chapa |
| layout (toolbars and menus) | disposición | default layout: disposición predeterminada; Restore Default Layout: Restaurar disposición predeterminada; Move to Group: Mover al grupo; Also Show in Group: Mostrar también en el grupo |
| along sketch lines (Build) | a lo largo de líneas de boceto | Chain: Cadena; Place along sketch lines: Colocar a lo largo de líneas de boceto; edge frame: marco de arista; left square: se dejan rectos |
| second direction (sketch pattern) | segunda dirección | Direction 2: Dirección 2; At Right Angles: En ángulo recto; As Stored: Como se guardó |
| Manage (the tab), other new tabs and groups | Gestionar | Parameters: Parámetros; Configurations: Configuraciones; Rules: Reglas; Design: Diseño; Curves: Curvas; Joinery: Carpintería; Project / Intersect: Proyectar / intersecar; Customize Toolbar…: Personalizar barra de herramientas…; Reset Toolbar: Restablecer barra de herramientas; Recompute All: Recalcular todo |
| sheet process | proceso de lámina | Metal: Metal; Board: Cartón (corrugated board: cartón ondulado; fluted plastic sheet: plástico alveolar; folding carton: cartulina plegable; corrugated polypropylene: polipropileno alveolar); Laser Sheet: Lámina láser; plate (laser-cut): placa |
| bend allowance, bend deduction | margen de pliegue, deducción de pliegue | Allowance (how the flat length is worked out): Cálculo del desarrollo; per 90°: por 90° |
| crease (board) | hendido | to crease: hender; crease line: línea de hendido; Crease Table: Tabla de hendidos; Crease Deduction: Deducción de hendido; flute (corrugated board): onda, tipo de onda; along/across the flutes: a lo largo de la onda / a través de la onda; blank: plancha |
| kerf (laser) | ancho de corte | kerf bend (living hinge): flexión por cortes (bisagra viva); slit: hendidura; Slit Lattice: Retícula de hendiduras; Row Pitch: Paso entre filas |
| finger joint | unión de dedos | finger: dedo; End Margin: Margen final; T-nut slot: ranura para tuerca en T; Mating Plate: Placa de acople; Flat Pack: Kit plano |
| glue flap | solapa de pegado | Taper: Estrechamiento; End Inset: Retranqueo final; Standard Box: Caja estándar |
| die line | línea de troquel | Export Die Line…: Exportar línea de troquel…; cut and crease lines: líneas de corte y hendido; engrave: grabado; score: marcado; nest (parts on a sheet): anidar |
| block (sketch) | bloque | block instance: instancia de bloque (not ocurrencia, an occurrence; not copia, a pattern instance); base point: punto base; Create Block: Crear bloque; Insert Block: Insertar bloque; Explode Block: Descomponer bloque; Edit Block: Editar bloque; Finish Block: Terminar bloque; Cancel Block: Cancelar bloque; Sketch Blocks: Bloques de boceto |
| Break, Split at Point, Blend Curve (sketch) | Partir, Dividir en punto, Curva de fusión | Trim: Recortar; break (the drawing view's) stays rotura |
| Extend to Meet (sketch) | Alargar hasta unir | Extend: Alargar; not Unir alone, which is the body Join |
| Sheet Parts (the tab) | Láminas | the tab of sheet metal, board and laser-cut sheet; sheet metal itself stays chapa, Convert to Sheet Metal stays Convertir en chapa |
| main menus | &Archivo, &Edición, &Ver, &Herramientas, Ay&uda | Tools › Preferences: Herramientas › Preferencias |
| driven, driving dimension | cota conducida, cota motriz | Driven: Conducida; fully constrained: totalmente restringido; unconstrained: sin restricciones; Auto Constrain: Restringir automáticamente |
| Fit Point Spline, Control Point Spline | Spline por puntos de ajuste, Spline por puntos de control | |
| explode | explosionar | exploded view: vista explosionada; Explode Block stays Descomponer bloque |
| box (the solid primitive) | caja | Box, Cylinder, Sphere, Torus: Caja, Cilindro, Esfera, Toroide; a carton box: caja de cartón; bounding box: cuadro delimitador |
| pieces (of a split body) | fragmentos | not piezas, which suggests components |
| interference | interferencia | wall thickness (a measure): espesor de pared; Home (the view): Vista inicial; Share (a project): Compartir; Connect: Conectar |

### German (de)

German (mitcad#2653) has its column as a table of its own, by the same
English terms as above; a cell's notes follow the term after a semicolon
or in brackets.

Style: the formal form, *Sie*, where a sentence
speaks to the user ("Möchten Sie die Änderungen speichern?"); commands,
buttons and menu items in the infinitive ("Skizze erstellen", "Speichern");
hints and tooltips impersonal, the result first ("Zum Schließen auf den
ersten Punkt klicken"). No English title case: nouns are capitalised, the
rest is not. Quotation marks „…“. Where two established CAD terms exist,
the shorter is used (the ribbon's labels).

Room (mitcad#2791): a label under a toolbar icon is elided past two and a
half icons (75 pixels at the default sizes, about 13 letters; Holzverbindung
and Drücken/Ziehen are just past it), so a long German name takes a short label
in the context `RibbonLabel`: Edit Materials… *Materialien*, Edit
Appearances… *Darstellungen* (the ribbon only; elsewhere an appearance
stays *Erscheinungsbild*), Design Properties… *Eigenschaften*, Export Bend
Table… *Biegetabelle*, New Setup *Aufspannung*, Auto Constrain
*Automatisch*, Fasteners *Befestigung*, Press Pull *Drück./Zieh.*, Wood
Joint *Holzverb.* (abbreviated as *Horiz./Vert.* and *Konfig.* are), Send to Slicer *Zum Slicer*, the
Flat Pattern View's and the Laser tab's Flat DXF *Abwicklung*. The
Assembly tab's buttons (mitcad#2859) have short labels in every language:
As-Built Joint *As-built*, Joint Origin *Ursprung*, Rigid Group *Starr*,
Drive Joint *Antreiben*, Animate Joint *Animieren*, Insert from Library
*Bibliothek*, Motion Study *Studie* (mitcad#7585). Build › Place's Mount
Component (mitcad#4453; *Komponente montieren* was elided) has the short label Mount in every language,
German *Montieren*. The
Preferences search field is *Suchen* (it is as wide as the page list under
it). `language-de.mitcad-ui` checks the German layout as Spanish's does
(marked for both layouts, mitcad#2779) and that no toolbar label of any
tab is elided, and that no label, button or chosen drop-down entry of the
Box and Extrude panels, the Appearances dialog and Preferences is cut
(`expect-texts-whole`, mitcad#2851).

| English | German (de) |
|---|---|
| design | Konstruktion (the document; a new design: neue Konstruktion; never Modell, which is ambiguous with an AI's Sprachmodell) |
| project | Projekt |
| Cloud project, Local project | Cloud-Projekt, lokales Projekt |
| version | Version; record a version: Version anlegen; Version History: Versionsverlauf |
| repository | Repository; remote: Remote-Repository |
| sync | synchronisieren; Sync: Synchronisieren; a sync: Synchronisierung |
| edit lock | Bearbeitungssperre; read-only: schreibgeschützt |
| live updates | Live-Aktualisierungen; broker: Broker |
| component | Komponente |
| occurrence | Vorkommen (not Instanz or Exemplar) |
| body | Körper; solid body: Volumenkörper; surface body: Flächenkörper; mesh body: Netzkörper |
| mesh | Netz; Convert Mesh: Netz konvertieren; Save as Mesh: Als Netz speichern |
| feature | Feature (plural Features) |
| sketch | Skizze; Create Sketch: Skizze erstellen; Finish Sketch: Skizze beenden |
| through the bodies (drawn) | durch die Körper; Sketches Through Bodies: Skizzen durch Körper; Selection Through Bodies: Auswahl durch Körper; Show All Sketches, Hide All Sketches: Alle Skizzen einblenden, Alle Skizzen ausblenden |
| 3D sketch | 3D-Skizze; Create 3D Sketch: 3D-Skizze erstellen; Convert to 3D Sketch: In 3D-Skizze umwandeln; 3D Sketch Palette: 3D-Skizzenpalette; route: Route |
| text (sketch) | Text; anchor: Anker; Position X, Y: Position X, Y; a text on a path: Text auf Pfad; QR code: QR-Code |
| Flex (the tool and what it lays) | Flex; the item: flexibles Teil (Teil after the first mention); node: Knoten; end of a pipe: Rohrende; twist: Verdrehung; bend radius on edge: Biegeradius über Kante; flat side: Breitseite; hose: Schlauch; wire: Leitung; strip: Band |
| relation (3D sketch) | Beziehung; Relations: Beziehungen; In plane: In Ebene; in-plane relation, Fix, dimension: Ebenenbeziehung, Ebenenfixierung, Ebenenbemaßung; Align X: X ausrichten; Keep Axis, Keep Plane: Auf Achse halten, In Ebene halten |
| On Sketch Plane | Auf Skizzenebene; Release from Plane: Von Ebene lösen; Release Plane: Ebene lösen |
| attach, detach (3D sketch) | verknüpfen, lösen; Attach: Verknüpfen; Detach: Lösen; linked reference: verknüpfte Referenz; source: Quelle; Replace Reference: Referenz ersetzen; reference curve: Referenzkurve; On Face: Auf Fläche |
| handle (3D sketch) | Griff; tangent handle: Tangentengriff; anchor: Anker; Pick Normal: Normale wählen; seen edge-on: von der Kante gesehen |
| wall (grown from sketch curves) | Wand; thin walls, ribs, webs: dünne Wände, Rippen, Stege; sketch plane: Skizzenebene; Thin Extrude: Dünne Extrusion |
| profile | Profil |
| curve | Kurve |
| line | Linie |
| arc | Bogen |
| circle | Kreis |
| rectangle | Rechteck |
| slot | Langloch |
| spline | Spline; fit point spline: Passpunkt-Spline; control point spline: Kontrollpunkt-Spline |
| point | Punkt |
| vertex | Eckpunkt |
| edge | Kante |
| face | Fläche (a body's face) |
| surface | Oberfläche (the surface of a face); Surface group: Flächen |
| plane | Ebene; construction plane: Arbeitsebene |
| axis | Achse; construction axis: Arbeitsachse |
| construction geometry | Konstruktionsgeometrie; Construct group: Konstruieren |
| constraint | Abhängigkeit |
| dimension | Bemaßung (a single one also Maß); Sketch Dimension: Skizzenbemaßung; driven, driving: getrieben, steuernd; fully constrained: vollständig bestimmt |
| parameter | Parameter; user parameter: Benutzerparameter |
| configuration | Konfiguration; option: Option; row: Zeile; rule: Regel; binding: Bindung (a configuration's only; input bindings are Tastenbelegung) |
| table | Tabelle; key column: Schlüsselspalte; parameter column: Parameterspalte |
| extrude | Extrusion (extrudieren) |
| revolve | Drehung (drehen) |
| sweep | Sweep (the feature; to sweep along: entlang führen) |
| loft | Erhebung |
| fillet | Abrundung (abrunden) |
| chamfer | Fase (fasen) |
| shell | Wandstärke (the feature; to shell: aushöhlen) |
| draft | Formschräge; taper angle: Verjüngungswinkel |
| hole | Bohrung; clearance hole: Durchgangsbohrung; tapped: mit Gewinde; press fit: Presspassung |
| Normal (a hole's fit, between Fine and Coarse) | Mittel, beside Fein and Grob, as ISO 273's series (never *Normal*, the label of the Normal direction; mitcad#5197) |
| thread | Gewinde |
| pattern | Muster; rectangular: rechteckiges Muster; circular: kreisförmiges Muster |
| mirror | Spiegeln (Spiegelung) |
| offset | Versatz; Offset Face: Fläche versetzen |
| split | Teilen (teilen) |
| combine | Kombinieren; join: Verbinden; cut: Ausschneiden; intersect: Schnittmenge |
| assembly | Baugruppe; Assemble group: Zusammenbauen |
| joint | Gelenk; a timber or frame joint (Build): Verbindung, never Gelenk |
| ground, unground (an occurrence) | fixieren, Fixierung aufheben; Ground: Fixieren; Unground: Fixierung aufheben; grounded: fixiert; never erden (electrical earthing); the render environment's ground: Boden |
| flexible (an occurrence, a subassembly) | flexibel; Flexible: Flexibel; rigid: starr |
| sheet metal | Blech; flat pattern: Abwicklung; bend: Biegung |
| drawing | Zeichnung; drawing book: Zeichnungsmappe |
| view (a drawing's) | Ansicht; base view: Basisansicht; Flat Pattern View: Abwicklungsansicht; projected: projizierte Ansicht; section: Schnittansicht; detail: Detailansicht; break: Unterbrechung; parent view: übergeordnete Ansicht; the 3D view: Ansichtsbereich |
| orientation cube | Ansichtswürfel; its faces, in capitals: VORNE, HINTEN, LINKS, RECHTS, OBEN, UNTEN |
| standard view | Vorderansicht, Rückansicht, Ansicht von links, Ansicht von rechts, Draufsicht, Untersicht, Isometrische Ansicht; each a whole text |
| sheet (a drawing's) | Blatt; template: Vorlage; title block: Schriftfeld; scale: Maßstab; first/third angle: Projektionsmethode 1/3 |
| drawing symbols | Symbole; balloon: Positionsnummer; center mark: Mittelpunktmarkierung; centerline: Mittellinie; datum label: Bezugskennzeichen; feature control frame: Toleranzrahmen; surface finish: Oberflächenbeschaffenheit; hatching: Schraffur; hole table: Bohrungstabelle |
| drawing dimensions | Bemaßung; ordinate: Koordinatenbemaßung; baseline: Bezugsbemaßung; chain: Kettenbemaßung; aligned: ausgerichtet |
| annotation | Beschriftung |
| note | Notiz |
| geometric tolerance | Form- und Lagetoleranz; straightness: Geradheit; flatness: Ebenheit; circularity: Rundheit; cylindricity: Zylinderform; profile of a line, of a surface: Linienform, Flächenform; parallelism: Parallelität; perpendicularity: Rechtwinkligkeit; angularity: Neigung; concentricity: Konzentrizität; runout: Lauf; datum: Bezug; fit: Passung; deviation: Abmaß; leader: Hinweislinie; characteristic: Toleranzart |
| comment | Kommentar; open: offen; addressed: bearbeitet; resolved: erledigt; resolution: Lösung; retarget: neu zuordnen; pin: Pin |
| bill of materials | Stückliste |
| cut list | Zuschnittliste; cut sheet: Zuschnittplan |
| stock (cut list) | Rohmaterial; stock length: Rohlänge; offcut: Reststück; kerf: Schnittfuge; running meters: laufende Meter; grade: Festigkeitsklasse; finish: Oberflächenbehandlung; part number: Teilenummer |
| opening (Build) | Öffnung; sill: Brüstung; partition: Trennwand; rough opening: Rohbauöffnung; top plate, bottom plate: Rähm, Schwelle; level (a building storey): Geschoss, never Ebene |
| material | Material; classes: Metal: Metall; Resin: Harz; Wood: Holz |
| material properties | Materialeigenschaften; material dataset: Materialdatensatz; Young's modulus: Elastizitätsmodul; Poisson's ratio: Querkontraktionszahl; yield strength: Streckgrenze; variant: Variante |
| built-in materials (their names) | integrierte Materialien; Steel: Stahl; Stainless Steel: Edelstahl; Cast Iron: Gusseisen; Aluminum: Aluminium; Copper: Kupfer; Brass: Messing; Titanium: Titan; ABS Plastic: ABS-Kunststoff; PLA Plastic: PLA-Kunststoff; Nylon: Nylon; Polycarbonate: Polycarbonat; Glass: Glas; Water: Wasser; Resin - Standard: Harz - Standard; PA (Nylon): PA (Nylon); ABS, ASA, PETG, PLA and TPU as they are |
| appearance | Erscheinungsbild |
| texture | Textur; base color: Grundfarbe; roughness: Rauheit; opacity: Deckkraft; emission: Emission |
| property set | Eigenschaftssatz; property type: Eigenschaftstyp |
| design policy | Konstruktionsrichtlinie; violation: Verstoß; sketch attachment: Skizzenbindung |
| timeline | Zeitachse |
| Browser | Browser |
| Preferences | Einstellungen; the menus File, Edit, View, Tools, Help: Datei, Bearbeiten, Ansicht, Extras, Hilfe |
| command | Befehl |
| command panel | Befehlsfenster; float the panel: abdocken; dock it: andocken |
| AI assistant | KI-Assistent; AI Assistants: KI-Assistenten |
| agent | Agent; custom agent: eigener Agent; custom command: eigener Befehl |
| chat, conversation | Unterhaltung; New Conversation: Neue Unterhaltung; chat history: Chatverlauf |
| model (an AI's) | Sprachmodell; never Konstruktion or Modell alone |
| sign in | anmelden; sign-in: Anmeldung; signed in: angemeldet |
| space, roles (MitCad Cloud) | Bereich; Spaces: Bereiche; My projects: Meine Projekte; Shared with you: Für Sie freigegeben; roles: Viewer: Betrachter; Reader: Leser; Commenter: Kommentator; Editor: Bearbeiter; Manager: Verwalter; Library Manager: Bibliotheksverwaltung (its toolbar label: Verwaltung); Copy to My Projects: In meine Projekte kopieren |
| API key | API-Schlüssel |
| configuration (an assistant's) | Einrichtung; a design's configuration: Konfiguration |
| extension (an assistant's) | Erweiterung |
| listener | Listener |
| cache | Cache; memory cache: Speicher-Cache; disk cache: Festplatten-Cache |
| formula | Formel; Formula Editor: Formeleditor; formula template: Formelvorlage |
| expression | Ausdruck |
| parent (component) | übergeordnete Komponente |
| body transfer | Körperübertragung |
| hybrid assembly | Hybridbaugruppe |
| snap | einrasten; snapped: eingerastet; the snap: Fang |
| preview | Vorschau |
| pick | wählen (a pick: Wahl); click: klicken |
| select | auswählen; selection: Auswahl |
| navigation | Navigation; pan: Verschieben; orbit: Orbit; zoom: Zoomen; left, middle, right drag: Ziehen mit linker, mittlerer, rechter Maustaste; middle button: mittlere Maustaste; trackpad: Trackpad; snapshot: Momentaufnahme |
| input bindings | Tastenbelegung; navigation bindings: Navigationsbelegung; modifier keys: Zusatztasten; a configuration's binding: Bindung |
| typed (a value) | eingegeben; a typed value: eingegebener Wert; type the radius: Radius eingeben |
| exit code, exit status | Exitcode |
| web viewer (a project's) | Web-Ansicht; Update Web Viewer: Web-Ansicht aktualisieren |
| layer (DXF, DWG, 3D print) | Layer (DXF, DWG); Schicht (3D print); never Ebene, which is a plane; layer height: Schichthöhe |
| view cube, orientation cube | Ansichtswürfel; its faces: VORNE, HINTEN, LINKS, RECHTS, OBEN, UNTEN |
| root component | Stammkomponente; the root's default name, Root: Stamm |
| render environment | Renderumgebung; light: Licht; point, spot, area light: Punktlicht, Spotlicht, Flächenlicht; sun: Sonne; ground: Boden; exposure: Belichtung; samples: Samples; denoise: Entrauschen; scene: Szene; render worker: Renderprozess |
| motion study | Bewegungsstudie; key: Schlüsselbild; step: Schritt |
| update | Update; release: Version; pre-release: Vorabversion; release notes: Versionshinweise; channel: Kanal |
| report (to the developers) | Bericht; feedback: Feedback; bug report: Fehlerbericht; the report kinds Bug, Tweak, Feature: Fehler, Verbesserung, Neue Funktion; issue form: Meldeformular; debug log: Debug-Protokoll |
| render | rendern |
| print (3D) | 3D-Druck; slicer: Slicer; print bed: Druckbett; print bed face: Auflagefläche |
| printer, process (3D print) | Drucker, Prozess; plate: Druckplatte; print value: Druckwert; nozzle: Düse; filament: Filament; purge volumes: Spülvolumen |
| preset (a slicer's) | Voreinstellung; filament preset: Filament-Voreinstellung; variant: Variante; built-in: integriert; My library: Meine Bibliothek |
| print (paper) | drucken; page: Seite; fit to page: an Seite anpassen; portrait/landscape: Hochformat/Querformat |
| tolerance | Toleranz |
| export | exportieren; Export…: Exportieren…; import: importieren |
| stored bodies | gespeicherte Körper; base feature: Basis-Feature; replay: wiedergeben |
| recover | wiederherstellen; autosave: automatisches Speichern; discard: verwerfen |
| library | Bibliothek; library component: Bibliothekskomponente; supplier: Lieferant |
| Start, Solid, Build, Make | Start, Volumenkörper, Bauen, Fertigung; Surface (the tab): Flächen |
| 3D Print, Laser, CNC | 3D-Druck, Laser, CNC; its groups Slice: Slicen, Printers: Drucker, Prepare: Vorbereiten, Setup: Aufspannung, 2D Milling: 2D-Fräsen, 3D Milling: 3D-Fräsen, Turning: Drehen, Toolpath: Werkzeugweg |
| Create, Modify, Inspect, Insert, Select | Erstellen, Ändern, Prüfen, Einfügen, Auswählen |
| Auto | Auto; an input's automatic value: Auto (%1) |
| Cancel | Abbrechen |
| member (Build) | Bauteil; timber: Bauholz; stud: Ständer; plate: Schwelle (bottom), Rähm (top); joist: Balken; rafter: Sparren; header: Sturz; trimmer: Laibungsständer |
| connector | Verbinder; junction: Verbindungsstelle |
| fastener | Befestigungselement; wood screw: Holzschraube; nail: Nagel; set screw: Gewindestift |
| miter | Gehrung; butt: Stumpfstoß |
| frame (coordinates) | Koordinatensystem; mount frame: Montagekoordinatensystem |
| joint motion | Drehung, Schiebung; Turn Z: Drehung Z; Slide Z: Schiebung Z; rest: Ruhewert |
| driver, follower | Antrieb, Folger |
| Machine Elements | Maschinenelemente |
| gear | Zahnrad; module: Modul; pressure angle: Eingriffswinkel; mesh (gears): Eingriff; backlash: Flankenspiel; profile shift: Profilverschiebung |
| pulley | Riemenscheibe; belt: Riemen; travel: Verfahrweg |
| bearing | Lager; rolling element: Wälzkörper |
| bore, hub, keyway | Bohrung, Nabe, Passfedernut |
| mortise and tenon | Schlitz und Zapfen; the command: Zapfenverbindung |
| equal spacing | gleichmäßige Teilung |
| rail | Schiene; guide rail: Führungsschiene |
| section (loft) | Querschnitt |
| relief (sheet metal) | Freistich; bend relief: Biegefreistich |
| hem | Falz |
| K-factor | K-Faktor |
| stitch, unstitch | Vernähen, Vernähung lösen |
| patch | Patch |
| thicken | Aufdicken |
| boss, rib (plastic) | Dom, Rippe |
| Anaglyph 3D | Anaglyphen-3D; stereo depth: Stereotiefe; convergence: Konvergenz |
| suppressed (a feature) | unterdrückt |
| pattern instance | Exemplar; not Vorkommen, an occurrence |
| helix, coil | Helix; coil: Wendel |
| replay (an import's history) | Wiedergabe; translated (an imported item): übertragen; not translated: nicht übertragen; decoded: dekodiert; history state: Verlaufszustand; attachment offset: Anbindungsversatz |
| counterbore, countersink, counterdrill | Zylindersenkung, Kegelsenkung, Senkbohrung |
| heat-set insert | Einschmelzgewinde; its hole: Einsatzbohrung |
| nut pocket | Muttertasche; width across flats: Schlüsselweite |
| print bridging (of a hole) | Brückendruck; bridged: überbrückt |
| stair run, riser, tread | Treppenlauf, Setzstufe, Trittstufe; landing: Podest |
| prime tower (3D print) | Reinigungsturm; brim: Rand; skirt: Skirt; raft: Raft; ironing: Glätten; retraction: Rückzug |
| key names | as the source writes them: Shift, Ctrl, Alt, Enter, Esc (Qt's own key texts in shortcuts may differ) |
| navigation bar, toolbar | Navigationsleiste, Symbolleiste; Pin to Navigation Bar: An Navigationsleiste anheften; Unpin from Navigation Bar: Von Navigationsleiste lösen; Pin to Toolbar: An Symbolleiste anheften |
| node, twist (a flexible item laid through the model) | Knoten, Verdrehung; Delete Node: Knoten löschen; Set Twist: Verdrehung festlegen; Reset Twist: Verdrehung zurücksetzen; tightest bend: engste Biegung; to route: verlegen; an end: Ende |
| gravity, let hang, keep shape (a hanging cable) | Schwerkraft, hängen lassen, Form beibehalten; Let It Hang: Hängen lassen; Gravity: Schwerkraft; Direction From: Richtung von; Clear Gravity: Schwerkraft entfernen; Damping: Dämpfung; Ends: Enden; Start Pinned: Anfang fixiert; End Pinned: Ende fixiert; pinned: fixiert; let go: freigeben; hangs free: hängt frei; settle, rest: einpendeln, in Ruhe; pulled tight: straff; fixed length: feste Länge; slack: locker |
| setup (CAM) | Aufspannung; New Setup: Neue Aufspannung; never Einrichtung or Einstellung |
| operation (CAM) | Bearbeitung; Facing: Planen; Contour: Kontur; Pocket: Tasche; Drill: Bohren; Adaptive Clearing: Adaptives Ausräumen; Rest Machining: Restmaterialbearbeitung; contour in a sentence: Konturbearbeitung |
| toolpath | Werkzeugweg; Generate: Berechnen; Simulate: Simulieren; Post Process…: Postprozessor…; the program: Programm |
| stock (CAM) | Rohteil; stock body: Rohteilkörper; margin: Zugabe; stock to leave: Aufmaß |
| work zero, work offset | Werkstücknullpunkt, Nullpunktverschiebung; probe the work zero: Werkstücknullpunkt antasten; G54–G59 as they are |
| machine (CNC) | Maschine; controller: Steuerung; travel: Verfahrbereich; tool changer: Werkzeugwechsler; router: CNC-Fräse; rapid: Eilgang; machine library: Maschinenbibliothek |
| tool (CAM) | Werkzeug; flat end mill: Schaftfräser; ball end mill: Kugelfräser; bull nose end mill: Torusfräser; drill: Bohrer; chamfer mill: Fasenfräser; engraving cutter: Gravierstichel; cutter: Fräser; tool library: Werkzeugbibliothek |
| flute length | Schneidenlänge; flutes: Schneiden; stick-out: Auskraglänge; corner radius: Eckenradius; point angle: Spitzenwinkel; shank: Schaft; holder: Halter; collet: Spannzange; collet nut: Spannmutter |
| spindle | Spindel; spindle speed: Spindeldrehzahl; coolant: Kühlung; flood: Überflutung; mist: Sprühnebel; air blast: Druckluft |
| feed | Vorschub; plunge feed: Eintauchvorschub; feeds and speeds: Schnittwerte; climb, conventional: Gleichlauf, Gegenlauf |
| heights, depths (CAM) | Höhen, Tiefen; clearance height: Freifahrhöhe; retract height: Rückzugshöhe; safe height: Sicherheitshöhe; step down: Zustelltiefe; stepover: seitliche Zustellung |
| entry (CAM) | Anfahren; plunge: Eintauchen; ramp: Rampe; helix: Helix; lead in and out: An- und Abfahrbögen; engagement: Eingriffswinkel |
| holding tab | Haltesteg; peck drilling: Tieflochbohren; canned cycle: Bohrzyklus der Steuerung |
| acknowledge (a warning) | bestätigen; Acknowledge Warning: Warnung bestätigen; Acknowledge All Warnings: Alle Warnungen bestätigen; acknowledged: bestätigt; Show Again: Wieder anzeigen |
| toolbar labels | Symbolleistenbeschriftung; Icons only: Nur Symbole; Labels under icons: Beschriftung unter Symbolen; the buttons' short labels (RibbonLabel): Sketch: Skizze; Section: Schnitt |
| Fill Hole, Bridge (Form) | Loch füllen, Brücke; an opening of the cage: Öffnung; quads: Vierecke; segments: Segmente; whole openings: ganze Öffnungen |
| shared miter | gemeinsame Gehrung; Miter Shared: Gehrung gemeinsam; the component an end meets: getroffene Komponente; Meets end %1 of %2: Trifft Ende %1 von %2; Leans: Neigung |
| rip (sheet metal) | Trennung (trennen); Rip Edges: Trennkanten; Bend Edges: Biegekanten; corner gap: Eckspalt; Convert to Sheet Metal: In Blech umwandeln |
| layout (toolbars and menus) | Layout; default layout: Standardlayout; Restore Default Layout: Standardlayout wiederherstellen; Move to Group: In Gruppe verschieben; Also Show in Group: Auch in Gruppe anzeigen |
| along sketch lines (Build) | entlang Skizzenlinien; Chain: Kette; Place along sketch lines: Entlang Skizzenlinien platzieren; edge frame: Kantenrahmen; left square: rechtwinklig belassen |
| second direction (sketch pattern) | zweite Richtung; Direction 2: Richtung 2; At Right Angles: Rechtwinklig; As Stored: Wie gespeichert |
| Manage (the tab), other new tabs and groups | Verwalten; Parameters: Parameter; Configurations: Konfigurationen; Rules: Regeln; Design: Konstruktion; Curves: Kurven; Joinery: Holzverbindungen; Project / Intersect: Projizieren / Schneiden; Customize Toolbar…: Symbolleiste anpassen…; Reset Toolbar: Symbolleiste zurücksetzen; Recompute All: Alles neu berechnen |
| sheet process | Plattenverfahren; Metal: Metall; Board: Karton (cardboard, corrugated board, fluted plastic sheet: Karton, Wellpappe, Hohlkammerplatte; folding carton: Faltschachtelkarton; corrugated polypropylene: PP-Hohlkammerplatte); Laser Sheet: Laserplatte; plate (laser-cut): Platte |
| bend allowance, bend deduction | Biegezugabe, Biegeabzug; Allowance: Abwicklungsberechnung; per 90°: je 90° |
| crease (board) | Rillung; to crease: rillen; crease line: Rilllinie; Crease Table: Rilltabelle; Crease Deduction: Rillabzug; flute: Welle, Wellenart; along/across the flutes: längs/quer zur Welle; blank: Zuschnitt |
| kerf (laser) | Schnittfuge; kerf bend (living hinge): Schlitzbiegung (Filmscharnier); slit: Schlitz; Slit Lattice: Schlitzmuster; Row Pitch: Reihenabstand |
| finger joint | Fingerzinken; finger: Zinke; End Margin: Endabstand; T-nut slot: T-Nut-Schlitz; Mating Plate: Gegenplatte; Flat Pack: Flachpaket |
| glue flap | Klebelasche; Taper: Verjüngung; End Inset: Endeinzug; Standard Box: Standardschachtel |
| die line | Stanzkontur; Export Die Line…: Stanzkontur exportieren…; cut and crease lines: Schnitt- und Rilllinien; engrave: Gravur; score: Ritzen; nest (parts on a sheet): verschachteln |
| block (sketch) | Block; block instance: Blockexemplar (not Vorkommen, an occurrence); base point: Basispunkt; Create Block: Block erstellen; Insert Block: Block einfügen; Explode Block: Block auflösen; Edit Block: Block bearbeiten; Finish Block: Block beenden; Cancel Block: Block abbrechen; Sketch Blocks: Skizzenblöcke |
| Break, Split at Point, Blend Curve (sketch) | Brechen, An Punkt teilen, Übergangskurve; Trim: Stutzen; the drawing view's break: Unterbrechung |
| Extend to Meet (sketch) | Bis zum Treffen verlängern; Extend: Verlängern; not Verbinden, which is the body Join |
| Sheet Parts (the tab) | Plattenteile; sheet metal itself stays Blech, Convert to Sheet Metal stays In Blech umwandeln |
| Drop Test (Simulate's tab and study type, and its panel) | Falltest; Drop Test Results: Falltestergebnisse; a drop test: ein Falltest, never *Fallstudie*, a case study; the panel's Fall and Knock: Fall, Stoß; never *Sturz*, Build's header (mitcad#7011) |

### French (fr)

French (mitcad#2651) has its column as a table of its own, by the same
English terms as above.

Style: the established terms of French CAD
software, not word-for-word translations (an extrude is an *extrusion*, a
fillet a *congé*, a pattern a *réseau*, a feature a *fonction*). A
command that makes a feature is named by the feature (Extrude:
Extrusion, Fillet: Congé); other commands, buttons, menu items and titles
take the infinitive in sentence case ("Créer une esquisse", "Terminer
l'esquisse", "Exporter…"); an instruction to the user
takes the imperative with *vous* ("Sélectionnez une face", "Cliquez sur le
premier point pour fermer"). Typography: a no-break space (U+00A0) before
`:`, `;`, `?` and `!` and inside guillemets, which replace English quotes
(`« %1 »`); so a `%1 :` label never breaks before its colon, and a status
line breaks only at ordinary spaces. Not in key names, times, ratios,
URLs, formulas or anything the user types (`Ctrl+S`, `12:30`, `1:2`). The
apostrophe is the straight one ('). Two plural forms, 0 and 1 singular. A
value never takes an elision or contraction: "de la fonction %1", "le
corps %1", not "d'%1" or "du %1"; a sentence is put around a value so its
gender does not matter. Suppress is *désactiver*, since *supprimer* is
delete. Merge (edges, faces, a mesh's facets) is *réunir*, *réunion*; a
git merge is an *intégration*.

Room (mitcad#2779): French runs about a fifth longer than English, so a
text with a fixed room takes its short form, as Spanish's does: the
Select group's Selection Filters button is *Filtres* (a label under an
icon is cut past two and a half icons), the Preferences search field
*Rechercher* (it is as wide as the page list under it). The language
smoke test checks French in both layouts.

| English | French (fr) |
|---|---|
| design | conception; une nouvelle conception |
| project | projet |
| Cloud project, Local project | projet cloud, projet local |
| version | version; enregistrer une version; Version History: Historique des versions |
| repository | dépôt; remote: dépôt distant |
| sync | synchroniser; Sync: Synchroniser; a sync: synchronisation |
| edit lock | verrou de modification; read-only: lecture seule |
| live updates | mises à jour en direct; broker: serveur relais |
| component | composant |
| occurrence | occurrence |
| body | corps; solid body: corps solide; surface body: corps surfacique; mesh body: corps maillé |
| mesh | maillage; Convert Mesh: Convertir le maillage; Save as Mesh: Enregistrer en maillage |
| feature | fonction; never caractéristique |
| sketch | esquisse; Create Sketch: Créer une esquisse; Finish Sketch: Terminer l'esquisse |
| through the bodies (drawn) | à travers les corps; Sketches Through Bodies: Esquisses à travers les corps; Selection Through Bodies: Sélection à travers les corps; Show All Sketches, Hide All Sketches: Afficher toutes les esquisses, Masquer toutes les esquisses |
| 3D sketch | esquisse 3D; Create 3D Sketch: Créer une esquisse 3D; Convert to 3D Sketch: Convertir en esquisse 3D; 3D Sketch Palette: Palette d'esquisse 3D; route: tracé |
| text (sketch) | texte; anchor: ancrage; Position X, Y: Position X, Y; a text on a path: texte sur une trajectoire; QR code: code QR |
| Flex (the tool and what it lays) | Flex; the item: élément souple (élément after the first mention); node: nœud; end of a pipe: extrémité; twist: torsion; bend radius on edge: rayon de pliage sur chant; flat side: face plate; hose: flexible; wire: fil; strip: bande |
| relation (3D sketch) | relation; Relations: Relations; In plane: Dans le plan; in-plane relation, Fix, dimension: relation dans le plan, fixation dans le plan, cote dans le plan; Align X: Aligner sur X; Keep Axis, Keep Plane: Garder sur l'axe, Garder dans le plan |
| On Sketch Plane | Sur le plan d'esquisse; Release from Plane: Libérer du plan; Release Plane: Libérer le plan |
| attach, detach (3D sketch) | lier, détacher; Attach: Lier; Detach: Détacher; linked reference: référence liée; source: source; Replace Reference: Remplacer la référence; reference curve: courbe de référence; On Face: Sur la face |
| handle (3D sketch) | poignée; tangent handle: poignée de tangence; anchor: ancrage; Pick Normal: Désigner la normale; seen edge-on: vu par la tranche |
| wall (grown from sketch curves) | paroi; sketch plane: plan d'esquisse; Thin Extrude: Extrusion mince |
| profile | profil |
| curve | courbe |
| line | ligne |
| arc | arc |
| circle | cercle |
| rectangle | rectangle |
| slot | rainure |
| spline | spline |
| point | point |
| vertex | sommet |
| edge | arête |
| face | face |
| surface | surface; Surface group: Surface |
| plane | plan; construction plane: plan de construction |
| axis | axe; construction axis: axe de construction |
| construction geometry | géométrie de construction; Construct group: Construire |
| constraint | contrainte |
| dimension | cote; Sketch Dimension: Cote d'esquisse |
| parameter | paramètre; user parameter: paramètre utilisateur |
| configuration | configuration; option: option; row: ligne; rule: règle; binding: association |
| table | tableau; key column: colonne clé; parameter column: colonne de paramètre |
| extrude | extrusion (extruder) |
| revolve | révolution |
| sweep | balayage (balayer) |
| loft | lissage |
| fillet | congé |
| chamfer | chanfrein (chanfreiner) |
| shell | coque |
| draft | dépouille; taper angle: angle de dépouille |
| hole | perçage (the feature), trou (the geometry); clearance hole: trou de passage; tapped: taraudé; press fit: ajustement serré |
| Normal (a hole's fit, between Fine and Coarse) | Moyen, beside Fin and Grossier (never *Normal*, the label of the Normal direction; mitcad#5197) |
| thread | filetage (thread of a hole: taraudage) |
| pattern | réseau; rectangular: réseau rectangulaire; circular: réseau circulaire |
| mirror | symétrie |
| offset | décalage; Offset Face: Décaler la face |
| split | scission (scinder) |
| combine | combiner; join: joindre; cut: couper |
| assembly | assemblage; Assemble group: Assembler |
| joint | liaison |
| ground, unground (an occurrence) | fixer, libérer; Ground: Fixer; Unground: Libérer; grounded: fixe; the render environment's ground: sol |
| flexible (an occurrence, a subassembly) | flexible; Flexible: Flexible; rigid there: rigide |
| sheet metal | tôlerie; flat pattern: déplié; bend: pli |
| drawing | mise en plan |
| view (a drawing's) | vue; base view: vue de base; Flat Pattern View: vue du déplié; projected: vue projetée; section: vue en coupe; detail: vue de détail; break: interruption; parent view: vue parente; the 3D view: la vue 3D |
| orientation cube | cube d'orientation; its faces: AVANT, ARRIÈRE, GAUCHE, DROITE, HAUT, BAS |
| standard view | Front View: Vue de face; Back View: Vue arrière; Left View, Right View: Vue de gauche, Vue de droite; Top View, Bottom View: Vue de dessus, Vue de dessous; Isometric View: Vue isométrique; each a whole text |
| sheet (a drawing's) | feuille; template: modèle; title block: cartouche; scale: échelle; first/third angle: premier/troisième dièdre |
| drawing symbols | symboles; balloon: repère; center mark: marque de centre; centerline: ligne d'axe; datum label: symbole de référence; feature control frame: cadre de tolérance; surface finish: état de surface; hatching: hachures; hole table: tableau des perçages |
| drawing dimensions | cotation; ordinate: cotation en coordonnées; baseline: cotation en parallèle; chain: cotation en chaîne; aligned: alignée |
| annotation | annotation |
| note | note |
| geometric tolerance | tolérance géométrique; straightness: rectitude; flatness: planéité; circularity: circularité; cylindricity: cylindricité; profile of a line, of a surface: forme d'une ligne, forme d'une surface; parallelism: parallélisme; perpendicularity: perpendicularité; angularity: inclinaison; concentricity: concentricité; runout: battement; datum: référence; fit: ajustement; deviation: écart; leader: ligne de repère; characteristic: caractéristique |
| comment | commentaire; open: ouvert; addressed: traité; resolved: résolu; resolution: résolution; retarget: réaffecter; pin: épingle |
| bill of materials | nomenclature |
| cut list | liste de débit; cut sheet: feuille de débit |
| stock (cut list) | brut; stock length: longueur brute; offcut: chute; kerf: trait de scie; running meters: mètres linéaires; grade: classe de résistance; finish: finition; part number: référence |
| opening (Build) | ouverture; sill: appui; partition: cloison; rough opening: ouverture brute; top plate, bottom plate: lisse haute, lisse basse |
| material | matériau; Metal: métal; Resin: résine; Wood: bois |
| material properties | propriétés du matériau; material dataset: jeu de données de matériaux; Young's modulus: module de Young; Poisson's ratio: coefficient de Poisson; yield strength: limite d'élasticité; a material's variant: variante |
| built-in materials (their names) | matériaux intégrés; Steel: Acier; Stainless Steel: Acier inoxydable; Cast Iron: Fonte; Aluminum: Aluminium; Copper: Cuivre; Brass: Laiton; Titanium: Titane; ABS Plastic: Plastique ABS; PLA Plastic: Plastique PLA; Nylon: Nylon; Polycarbonate: Polycarbonate; Glass: Verre; Water: Eau; Resin - Standard: Résine - standard; PA (Nylon): PA (nylon) |
| appearance | apparence |
| texture | texture; base color: couleur de base; roughness: rugosité; opacity: opacité; emission: émission |
| property set | jeu de propriétés; property type: type de propriété |
| design policy | charte de conception; violation: non-conformité; sketch attachment: rattachement des esquisses |
| timeline | chronologie |
| Browser | Navigateur |
| Preferences | Préférences |
| command | commande |
| command panel | panneau de commande; float the panel: détacher le panneau; dock it: ancrer le panneau |
| AI assistant | assistant IA; AI Assistants: Assistants IA |
| agent | agent; custom agent: agent personnalisé; custom command: commande personnalisée |
| chat, conversation | conversation; New Conversation: Nouvelle conversation; chat history: historique des conversations |
| model (an AI's) | modèle de langage (modèle alone in its own context); never conception |
| sign in | se connecter; sign-in: connexion; signed in: connecté |
| space, roles (MitCad Cloud) | espace; Spaces: Espaces; My projects: Mes projets; Shared with you: Partagés avec vous; roles: Viewer: Observateur; Reader: Lecteur; Commenter: Commentateur; Editor: Éditeur; Manager: Gestionnaire; Library Manager: Gestionnaire de bibliothèques; Copy to My Projects: Copier dans mes projets |
| API key | clé API |
| configuration (an assistant's) | réglages (a design's configuration: configuration) |
| extension (an assistant's) | extension |
| listener | écouteur |
| cache | cache; memory cache: cache mémoire; disk cache: cache disque |
| formula | formule; Formula Editor: Éditeur de formules; formula template: modèle de formule |
| expression | expression |
| parent (component) | composant parent |
| body transfer | transfert de corps |
| hybrid assembly | assemblage hybride |
| snap | accrocher; snapped: accroché |
| preview | aperçu |
| pick | désigner |
| select | sélectionner; selection: sélection |
| navigation | navigation; pan: panoramique; orbit: orbite; zoom: zoom; left, middle, right drag: glisser gauche, glisser milieu, glisser droit; middle button: bouton du milieu; trackpad: pavé tactile; snapshot: instantané |
| input bindings | affectations d'entrée; navigation bindings: affectations de navigation; modifier keys: touches de modification; a configuration's binding: association |
| typed (a value) | saisi; a typed value: valeur saisie; type the radius: saisissez le rayon |
| exit code, exit status | code de sortie |
| web viewer (a project's) | visionneuse web; Update Web Viewer: Mettre à jour la visionneuse web |
| layer (DXF, DWG, 3D print) | calque (DXF, DWG), couche (3D print); never plan; layer height: hauteur de couche |
| view cube, orientation cube | cube d'orientation |
| root component | composant racine; Root: Racine |
| render environment | environnement de rendu; light: lumière; point, spot, area light: lumière ponctuelle, projecteur, lumière surfacique; sun: soleil; ground: sol; exposure: exposition; samples: échantillons; denoise: débruitage; scene: scène; render worker: processus de rendu |
| motion study | étude de mouvement; key: image clé; step: pas |
| update | mise à jour; release: version; pre-release: préversion; release notes: notes de version; channel: canal |
| report (to the developers) | rapport; feedback: commentaires; bug report: rapport de bogue; Bug, Tweak, Feature: Bogue, Ajustement, Fonctionnalité; issue form: formulaire de signalement; debug log: journal de débogage |
| render | rendu (effectuer le rendu) |
| print (3D) | impression 3D; slicer: trancheur; print bed: plateau d'impression |
| printer, process (3D print) | imprimante, procédé; plate: plateau; print value: valeur d'impression; nozzle: buse; filament: filament; purge volumes: volumes de purge |
| preset (a slicer's) | préréglage; filament preset: préréglage de filament; variant: variante; built-in: intégré; My library: Ma bibliothèque |
| print (paper) | imprimer; page: page; fit to page: ajuster à la page; portrait/landscape: portrait/paysage |
| tolerance | tolérance |
| export | exporter; Export…: Exporter…; import: importer |
| stored bodies | corps enregistrés; base feature: fonction de base; replay: rejouer |
| recover | récupérer; autosave: enregistrement automatique; discard: abandonner |
| library | bibliothèque; library component: composant de bibliothèque; supplier: fournisseur |
| Start, Solid, Build, Make | Accueil, Solide, Construction, Fabrication |
| 3D Print, Laser, CNC | Impression 3D, Laser, CNC; Slice: Tranchage; Printers: Imprimantes; Prepare: Préparer; Setup: Montage; 2D Milling: Fraisage 2D; 3D Milling: Fraisage 3D; Turning: Tournage; Toolpath: Parcours d'outil |
| Create, Modify, Inspect, Insert, Select | Créer, Modifier, Inspecter, Insérer, Sélectionner |
| Auto | Auto; Auto (%1) |
| Cancel | Annuler |
| member (Build) | élément de structure; timber: bois de charpente; stud: montant; plate: lisse; joist: solive; rafter: chevron; header: linteau; trimmer: montant d'ouverture |
| connector | connecteur; junction: jonction |
| fastener | fixation; wood screw: vis à bois; nail: clou; set screw: vis de pression |
| miter | onglet; butt: bout à bout |
| frame (coordinates) | repère; mount frame: repère de montage |
| joint motion | rotation, glissement; Turn Z: Rotation Z; Slide Z: Glissement Z; rest: valeur de repos |
| driver, follower | menant, mené |
| Machine Elements | Éléments de machine |
| gear | engrenage; module: module; pressure angle: angle de pression; mesh (gears): engrènement; backlash: jeu de denture; profile shift: déport de profil |
| pulley | poulie; belt: courroie; travel: course |
| bearing | roulement; rolling element: élément roulant |
| bore, hub, keyway | alésage, moyeu, rainure de clavette |
| mortise and tenon | tenon et mortaise; the command: Tenon-mortaise |
| equal spacing | répartition égale |
| rail | rail; guide rail: rail de guidage |
| section (loft) | section |
| relief (sheet metal) | dégagement; bend relief: dégagement de pli |
| hem | ourlet |
| K-factor | facteur K |
| stitch, unstitch | coudre, découdre |
| patch | surface de remplissage; the command Patch: Remplissage |
| thicken | épaissir |
| boss, rib (plastic) | bossage, nervure |
| Anaglyph 3D | Anaglyphe 3D; stereo depth: profondeur stéréo; convergence: convergence |
| suppressed (a feature) | désactivé; Suppress: Désactiver; Unsuppress: Réactiver; never supprimé, which is deleted |
| pattern instance | instance; not occurrence |
| helix, coil | hélice |
| replay (an import's history) | rejeu; translated: converti; not translated: non converti; decoded: décodé |
| counterbore, countersink, counterdrill | lamage, fraisure, contre-perçage |
| heat-set insert | insert thermique; its hole: trou d'insert |
| nut pocket | logement d'écrou; width across flats: surplat |
| print bridging (of a hole) | pontage d'impression; bridged: ponté |
| stair run, riser, tread | volée, contremarche, marche; landing: palier |
| prime tower (3D print) | tour de purge; brim: bordure; skirt: jupe; raft: radeau; ironing: repassage; retraction: rétraction |
| key names | Shift, Ctrl, Alt, Enter; as on the keyboard, never translated (not Maj, not Entrée) |
| navigation bar, toolbar | barre de navigation, barre d'outils; Pin to Navigation Bar: Épingler à la barre de navigation; Unpin from Navigation Bar: Retirer de la barre de navigation; Pin to Toolbar: Épingler à la barre d'outils |
| node, twist (a flexible item laid through the model) | nœud, torsion; Delete Node: Supprimer le nœud; Set Twist: Définir la torsion; Reset Twist: Réinitialiser la torsion; tightest bend: courbure la plus serrée; to route: acheminer; an end: extrémité |
| gravity, let hang, keep shape (a hanging cable) | gravité, laisser pendre, garder la forme; Let It Hang: Laisser pendre (Gravity: Gravité; Direction From: Direction depuis; Clear Gravity: Retirer la gravité; Damping: Amortissement; Ends: Extrémités; Start Pinned: Début fixé; End Pinned: Fin fixée); pinned: fixé (pin: fixer); let go: relâcher; hangs free: pend librement; settle, rest: se stabiliser, au repos; pulled tight: tendu; fixed length: longueur fixe; slack: mou |
| setup (CAM) | montage; New Setup: Nouveau montage; never réglage, which is a setting |
| operation (CAM) | opération; Facing: Surfaçage; Contour: Contournage; Pocket: Poche; Drill: Perçage; Adaptive Clearing: Ébauche adaptative; Rest Machining: Reprise d'usinage |
| toolpath | parcours d'outil; Generate: Générer; Simulate: Simuler; Post Process…: Post-traiter…; the program: programme |
| stock (CAM) | brut; stock body: corps brut; margin: marge; stock to leave: surépaisseur |
| work zero, work offset | origine pièce, décalage d'origine; probe the work zero: palper l'origine pièce; G54–G59 as they are |
| machine (CNC) | machine; controller: commande numérique; travel: courses; tool changer: changeur d'outils; router: défonceuse CNC; rapid: avance rapide; machine library: bibliothèque de machines |
| tool (CAM) | outil; flat end mill: fraise deux tailles; ball end mill: fraise hémisphérique; bull nose end mill: fraise torique; drill: foret; chamfer mill: fraise à chanfreiner; engraving cutter: outil de gravure; cutter: fraise; tool library: bibliothèque d'outils |
| flute length | longueur de coupe; flutes: dents; stick-out: dépassement; corner radius: rayon de bec; point angle: angle de pointe; shank: queue; holder: porte-outil; collet: pince; collet nut: écrou de pince |
| spindle | broche; spindle speed: vitesse de broche; coolant: arrosage; flood: arrosage abondant; mist: brouillard; air blast: soufflage d'air |
| feed | avance; plunge feed: avance de plongée; feeds and speeds: conditions de coupe; climb, conventional: en avalant, en opposition |
| heights, depths (CAM) | hauteurs, profondeurs; clearance height: hauteur de dégagement; retract height: hauteur de retrait; safe height: hauteur de sécurité; step down: profondeur de passe; stepover: pas latéral |
| entry (CAM) | entrée; plunge: plongée; ramp: rampe; helix: hélice; lead in and out: entrée et sortie; engagement: engagement |
| holding tab | attache; peck drilling: perçage avec débourrage; canned cycle: cycle fixe |
| acknowledge (a warning) | acquitter; Acknowledge Warning: Acquitter l'avertissement; Acknowledge All Warnings: Acquitter tous les avertissements; acknowledged: acquitté; Show Again: Afficher de nouveau |
| toolbar labels | libellés de la barre d'outils; Icons only: Icônes seules; Labels under icons: Libellés sous les icônes; Sketch: Esquisse; Section: Coupe |
| Fill Hole, Bridge (Form) | Combler le trou, Pont; an opening of the cage: ouverture; quads: quadrangles; segments: segments; whole openings: ouvertures entières |
| shared miter | onglet partagé; Miter Shared: Partagé; the component an end meets: composant rencontré; Meets end %1 of %2: Rencontre l'extrémité %1 de %2; Leans: Inclinaison |
| rip (sheet metal) | déchirure (déchirer); Rip Edges: Arêtes de déchirure; Bend Edges: Arêtes de pli; corner gap: jeu d'angle; Convert to Sheet Metal: Convertir en tôlerie |
| layout (toolbars and menus) | disposition; default layout: disposition par défaut; Restore Default Layout: Restaurer la disposition par défaut; Move to Group: Déplacer vers le groupe; Also Show in Group: Afficher aussi dans le groupe |
| along sketch lines (Build) | le long des lignes d'esquisse; Chain: Chaîne; Place along sketch lines: Placer le long des lignes d'esquisse; edge frame: repère d'arête; left square: laissées d'équerre |
| second direction (sketch pattern) | deuxième direction; Direction 2: Direction 2; At Right Angles: À angle droit; As Stored: Tel qu'enregistré |
| Manage (the tab), other new tabs and groups | Gérer; Parameters: Paramètres; Configurations: Configurations; Rules: Règles; Design: Conception; Curves: Courbes; Joinery: Assemblages bois; Project / Intersect: Projeter / intersection; Customize Toolbar…: Personnaliser la barre d'outils…; Reset Toolbar: Réinitialiser la barre d'outils; Recompute All: Tout recalculer |
| sheet process | procédé de feuille; Metal: Métal; Board: Carton (cardboard, corrugated board, fluted plastic sheet: carton, carton ondulé, plastique alvéolaire; folding carton: carton plat; corrugated polypropylene: polypropylène alvéolaire); Laser Sheet: Plaque laser; plate (laser-cut): plaque |
| bend allowance, bend deduction | tolérance de pliage, déduction de pliage; Allowance: Calcul du développé; per 90°: pour 90° |
| crease (board) | rainage (rainer); creasing, crease line: rainage, ligne de rainage; Crease Table: Table de rainage; Crease Deduction: Déduction de rainage; flute: cannelure, type de cannelure; along/across the flutes: dans le sens / en travers des cannelures; blank: flan |
| kerf (laser) | saignée; kerf bend (living hinge): pliage par fentes (charnière vivante); slit: fente; Slit Lattice: Motif de fentes; Row Pitch: Pas des rangées |
| finger joint | assemblage à créneaux; finger: créneau; End Margin: Marge d'extrémité; T-nut slot: encoche d'écrou en T; Mating Plate: Plaque de jonction; Flat Pack: Kit à plat |
| glue flap | patte de collage; Taper: Rétrécissement; End Inset: Retrait d'extrémité; Standard Box: Boîte standard |
| die line | tracé de découpe; Export Die Line…: Exporter le tracé de découpe…; cut and crease lines: lignes de découpe et de rainage; engrave: gravure; score: marquage; nest: imbriquer |
| block (sketch) | bloc; block instance: référence de bloc (not instance, a pattern instance; not occurrence); base point: point de base; Create Block: Créer un bloc; Insert Block: Insérer un bloc; Explode Block: Décomposer le bloc; Edit Block: Modifier le bloc; Finish Block: Terminer le bloc; Cancel Block: Annuler le bloc; Sketch Blocks: Blocs d'esquisse |
| Break, Split at Point, Blend Curve (sketch) | Couper, Scinder au point, Courbe de raccordement; Trim: Ajuster; break (the drawing view's): interruption |
| Extend to Meet (sketch) | Prolonger jusqu'à; Extend: Prolonger; not Joindre, which is the body Join |
| Sheet Parts (the tab) | Tôlerie et panneaux, also the Panelize option, the build lists' tab and its PDF's title (mitcad#5786: the tab holds sheet metal, board and laser-cut sheet, so not *tôlerie* alone); a sheet part: pièce en tôle ou en plaque, pièces en tôle ou en plaque (the Sheet part filter: Pièce en tôle ou en plaque; the sheet list: la liste des pièces en tôle ou en plaque); sheet metal itself: tôlerie; flat pattern: déplié; Convert to Sheet Metal: Convertir en tôlerie |
| Finish (Drawing's short label, the surface finish symbol) | Rugosité (the command keeps État de surface; the whole term does not fit under the icon, mitcad#4800) |

### Polish (pl)

Polish (contributed in mitcad/Mitcad#583, completed in mitcad#3005, see
[Contributions](#contributions)) follows the terms of the CAD and CAM
programs people use in Polish and of Polish technical drawing (PN-EN ISO),
not word-for-word translations. Its column is a table of its own, by the
same English terms as above. Style:

- Commands, buttons and menu items are imperatives in the singular
  ("Utwórz szkic", "Zapisz", "Odsuń ścianę"); a "Click … to …" text is
  "Kliknij …, aby …" ("Kliknij pierwszy punkt, aby zamknąć").
- Sentence case, no English title case ("Create New Sketch" is "Utwórz
  nowy szkic"). Quotation marks are „…”.
- A model message that starts lowercase stays lowercase.
- Plurals: three forms, as Qt's rule for `pl` has them: one for 1, one for
  2–4 (22–24, 32–34, …), one for 0, 5–21 and the rest ("%n ściana",
  "%n ściany", "%n ścian"); a model message's count is a plural template
  of its own ([The model's messages](#the-models-messages)). A count put
  in with `%1` rather than `%n` stands after a colon or in brackets
  ("krawędzie: %1"), so that the noun never needs a case for the number.
- Units of angle in a label are the symbol: "Point Angle (deg)" is "Kąt
  wierzchołkowy (°)".

| English | Polish (pl) | Note |
|---|---|---|
| design | model | |
| project | projekt | |
| Cloud project, Local project | projekt w chmurze, projekt lokalny | |
| version | wersja | |
| repository | repozytorium | |
| sync | synchronizować | |
| edit lock | blokada edycji | |
| live updates | aktualizacje na żywo | |
| component | komponent | |
| occurrence | wystąpienie | |
| body | bryła | |
| mesh | siatka | |
| feature | operacja | |
| sketch | szkic | |
| through the bodies (drawn) | przez bryły | |
| 3D sketch | szkic 3D | |
| text (sketch) | tekst | |
| Flex (the tool and what it lays) | Flex | |
| relation (3D sketch) | relacja | |
| On Sketch Plane | Na płaszczyźnie szkicu | |
| attach, detach (3D sketch) | dołączyć, odłączyć | |
| handle (3D sketch) | uchwyt | |
| wall (grown from sketch curves) | ścianka (budynku: ściana) | |
| profile | profil | |
| curve | krzywa | |
| line | linia | |
| arc | łuk | |
| circle | okrąg | |
| rectangle | prostokąt | |
| slot | rowek | |
| spline | splajn | a shaft's spline: wielowypust |
| point | punkt | |
| vertex | wierzchołek | |
| edge | krawędź | |
| face | ściana | |
| surface | powierzchnia | |
| plane | płaszczyzna | |
| axis | oś | |
| construction geometry | geometria konstrukcyjna | |
| constraint | wiązanie | |
| dimension | wymiar | |
| parameter | parametr | |
| configuration | konfiguracja | |
| table | tabela | |
| extrude | wyciągnięcie | |
| revolve | obrót | |
| sweep | przeciągnięcie | |
| loft | wyciągnięcie złożone | |
| fillet | zaokrąglenie | |
| chamfer | faza, fazowanie | |
| shell | skorupa | |
| draft | pochylenie | |
| hole | otwór | |
| Normal (a hole's fit, between Fine and Coarse) | Średnie | beside Dokładne and Zgrubne; never *Normalny*, the label of the Normal direction (mitcad#5197) |
| thread | gwint | |
| pattern | szyk | |
| mirror | lustro | |
| offset | odsunięcie | |
| split | podział | |
| combine | połącz | |
| assembly | złożenie | |
| joint | połączenie | |
| ground, unground (an occurrence) | unieruchomić, zwolnić | |
| flexible (an occurrence, a subassembly) | elastyczny | |
| sheet metal | blacha | |
| drawing | rysunek | |
| view (a drawing's) | widok | |
| orientation cube | kostka orientacji | |
| standard view | Widok z przodu, z tyłu, z lewej, z prawej, z góry, z dołu | |
| sheet (a drawing's) | arkusz | |
| drawing symbols | symbole | |
| drawing dimensions | wymiarowanie | |
| annotation | adnotacja | |
| interference (the inspection) | kolizja | Interference: Kolizje; a press fit's interference: wcisk (never *wcisk* for the inspection; mitcad#7949) |
| note | notatka | |
| geometric tolerance | tolerancja geometryczna | |
| comment | komentarz | |
| bill of materials | zestawienie materiałów | |
| cut list | lista cięć | |
| stock (cut list) | półfabrykat | |
| opening (Build) | otwór | |
| material | materiał | |
| material properties | właściwości materiału | |
| built-in materials (their names) | wbudowane materiały | |
| appearance | wygląd | |
| texture | tekstura | |
| property set | zestaw właściwości | |
| design policy | zasady modelu | |
| timeline | oś czasu | |
| Browser | Przeglądarka | |
| Preferences | Preferencje | |
| command | polecenie | |
| command panel | panel polecenia | |
| AI assistant | asystent AI | |
| agent | agent | |
| chat, conversation | rozmowa | |
| model (an AI's) | model językowy | |
| sign in | zalogować się | |
| API key | klucz API | |
| configuration (an assistant's) | ustawienia | |
| extension (an assistant's) | rozszerzenie | |
| listener | usługa nasłuchująca | |
| cache | pamięć podręczna | |
| formula | formuła | |
| expression | wyrażenie | |
| parent (component) | komponent nadrzędny | |
| body transfer | przeniesienie brył | |
| hybrid assembly | złożenie hybrydowe | |
| snap | przyciągać | |
| preview | podgląd | |
| pick | wskazać | |
| select | zaznaczyć | |
| navigation | nawigacja | |
| input bindings | przypisania klawiszy | |
| typed (a value) | wpisany | |
| exit code, exit status | kod wyjścia | |
| web viewer (a project's) | podgląd WWW | |
| layer (DXF, DWG, 3D print) | warstwa | |
| view cube, orientation cube | kostka orientacji | |
| root component | komponent główny | |
| render environment | środowisko renderowania | |
| motion study | badanie ruchu | |
| update | aktualizacja | |
| report (to the developers) | raport | |
| render | renderować | |
| print (3D) | druk 3D | |
| printer, process (3D print) | drukarka, proces | |
| preset (a slicer's) | ustawienie wstępne | |
| print (paper) | drukować | |
| tolerance | tolerancja | |
| export | eksportować | |
| stored bodies | zapisane bryły | |
| recover | odzyskać | |
| library | biblioteka | |
| Start, Solid, Build, Make | Start, Bryła, Budowa, Wytwarzanie | |
| 3D Print, Laser, CNC | Druk 3D, Laser, CNC | |
| Create, Modify, Inspect, Insert, Select | Utwórz, Modyfikuj, Sprawdź, Wstaw, Zaznacz | |
| Auto | Auto | |
| Cancel | Anuluj | |
| member (Build) | element konstrukcyjny | |
| connector | łącznik | |
| fastener | łącznik | |
| miter | ucios | |
| frame (coordinates) | układ | |
| joint motion | obrót, przesuw | |
| driver, follower | napędzające, napędzane | |
| Machine Elements | Elementy maszyn | |
| gear | koło zębate | worm, worm wheel: ślimak, ślimacznica; crown gear: koło koronowe; sun, planets, carrier: koło słoneczne, satelity, jarzmo |
| pulley | koło pasowe | |
| bearing | łożysko | |
| bore, hub, keyway | otwór, piasta, rowek wpustowy | |
| mortise and tenon | czop i gniazdo | |
| equal spacing | równy odstęp | |
| rail | prowadnica | |
| section (loft) | przekrój | |
| relief (sheet metal) | podcięcie | |
| hem | zawinięcie | |
| K-factor | współczynnik K | |
| stitch, unstitch | zszyj, rozszyj | |
| patch | łata | |
| thicken | pogrubienie | |
| boss, rib (plastic) | występ, żebro | |
| Anaglyph 3D | anaglif 3D | |
| suppressed (a feature) | wygaszony | |
| pattern instance | kopia | |
| helix, coil | helisa, zwój | |
| replay (an import's history) | odtworzenie | |
| counterbore, countersink, counterdrill | pogłębienie walcowe, pogłębienie stożkowe, wiercenie stopniowe | |
| heat-set insert | wkładka wtapiana | |
| nut pocket | gniazdo na nakrętkę | |
| print bridging (of a hole) | mostkowanie | |
| stair run, riser, tread | bieg, podstopnica, stopnica | |
| prime tower (3D print) | wieża czyszcząca | |
| key names | Shift, Ctrl, Alt, Enter | |
| navigation bar, toolbar | pasek nawigacji, pasek narzędzi | |
| node, twist (a flexible item laid through the model) | węzeł, skręcenie | |
| gravity, let hang, keep shape (a hanging cable) | grawitacja, swobodny zwis, zachowaj kształt | |
| setup (CAM) | zamocowanie | |
| operation (CAM) | zabieg | |
| toolpath | ścieżka narzędzia | |
| stock (CAM) | półfabrykat | |
| work zero, work offset | punkt zerowy przedmiotu, układ przedmiotu | |
| machine (CNC) | maszyna | |
| tool (CAM) | narzędzie | |
| flute length | długość ostrzy | |
| spindle | wrzeciono | |
| feed | posuw | |
| heights, depths (CAM) | wysokości, głębokości | |
| entry (CAM) | wejście | |
| holding tab | mostek mocujący | |
| acknowledge (a warning) | potwierdzić | |
| toolbar labels | etykiety paska narzędzi | |
| Fill Hole, Bridge (Form) | Wypełnij otwór, Mostek | |
| shared miter | wspólny ucios | |
| rip (sheet metal) | rozcięcie | |
| layout (toolbars and menus) | układ | |
| along sketch lines (Build) | wzdłuż linii szkicu | |
| second direction (sketch pattern) | drugi kierunek | |
| Manage (the tab), other new tabs and groups | Zarządzaj | |
| sheet process | proces arkuszowy | |
| bend allowance, bend deduction | naddatek na gięcie, odliczenie na gięcie | |
| crease (board) | big (bigowanie) | |
| kerf (laser) | rzaz | |
| finger joint | połączenie wczepowe | |
| glue flap | zakładka do klejenia | |
| die line | linia wykrojnika | |
| block (sketch) | blok | |
| Break, Split at Point, Blend Curve (sketch) | Przerwij, Podziel w punkcie, Krzywa przejściowa | |
| Extend to Meet (sketch) | Wydłuż do przecięcia | |
| Sheet Parts (the tab) | Części arkuszowe | |
| lofted flange | kołnierz złożony | the command: Kołnierz złożony |
| formed bend (a body's own) | gięcie formowane | |
| bead (sheet metal) | przetłoczenie | |
| wood joint | połączenie stolarskie | |
| weld | spoina | weld symbol: symbol spoiny; fillet weld: spoina pachwinowa; field weld: spoina montażowa |
| post (CAM postprocessor) | postprocesor | My Post: Mój postprocesor |
| sub-spindle, live tool (lathe) | przeciwwrzeciono, narzędzie napędzane | insert, holder: płytka, oprawka |
| exploded view, explode | widok rozstrzelony, rozstrzel | Explode Block stays Rozbij blok |
| Edit in Place | Edytuj w miejscu | |
| drawing book | zbiór rysunków | |
| construction set | zestaw konstrukcyjny | |
| nest (flat patterns, components) | rozmieść | Nest Flat Patterns: Rozmieść rozwinięcia |
| simulation study | badanie symulacyjne | Simulate (the tab): Symulacja; study: badanie; New Study: Nowe badanie; static analysis: analiza statyczna; load case: przypadek obciążenia |
| support (simulation) | podpora | Supports: Podpory; Fixed: Utwierdzenie; Frictionless: Bez tarcia; Pin: Sworzeń; Displacement: Przemieszczenie; prescribe (a displacement): zadać |
| load (simulation) | obciążenie | Loads: Obciążenia; Force: Siła; Pressure: Ciśnienie; Moment: Moment; Remote Load: Obciążenie zdalne; Bearing Load: Obciążenie łożyskowe; Gravity: Grawitacja |
| meshing (simulation) | generowanie siatki | Mesh Settings: Ustawienia siatki; element: element; Element Size: Rozmiar elementu; Growth Rate: Współczynnik wzrostu; mesher: generator siatki; node: węzeł |
| solve (simulation) | rozwiązać | Solve: Rozwiąż (the group: Rozwiązanie); Cancel Solve: Anuluj rozwiązywanie; solver: solwer; stiffness: sztywność; degrees of freedom: stopnie swobody |
| results (simulation) | wyniki | stress: naprężenie; Von Mises stress: Naprężenie von Misesa; principal stress: naprężenie główne; displacement: przemieszczenie; deformation: odkształcenie; Undeformed: Nieodkształcone; Exaggerated: Przeskalowane |

### Hungarian (hu)

Hungarian style: the interface addresses the user formally, in the polite
imperative ("Kattintson", "Válassza ki"), and a "Click … to …" text is
"Kattintson …, hogy …" or says the result first. Commands, buttons and
menu items are verbal nouns ("Mentés", "Megnyitás"), and only the first
word of a command or title takes a capital. Quotation marks are „…”. A
noun after a number stays in the singular ("3 test", "%n él"), so a
message with `%n` has one form, and a count inserted with `%1` needs no
case ending. A value inserted with `%1` takes no suffix: the translation
puts an article before it ("a(z) %1") or a colon after it.

| English | Hungarian (hu) |
|---|---|
| design | terv |
| project | projekt |
| Cloud project, Local project | felhőprojekt, helyi projekt |
| version | verzió |
| repository | repozitórium |
| sync | szinkronizálás |
| edit lock | szerkesztési zár |
| live updates | élő frissítések |
| component | komponens |
| occurrence | példány |
| body | test |
| mesh | háló |
| feature | jellemző |
| sketch | vázlat |
| through the bodies (drawn) | testeken át |
| 3D sketch | 3D vázlat |
| text (sketch) | szöveg |
| Flex (the tool and what it lays) | Flex |
| relation (3D sketch) | viszony |
| On Sketch Plane | A vázlatsíkon |
| attach, detach (3D sketch) | rögzít, leválaszt |
| handle (3D sketch) | fogantyú |
| wall (grown from sketch curves) | fal |
| profile | profil |
| curve | görbe |
| line | vonal |
| arc | ív |
| circle | kör |
| rectangle | téglalap |
| slot | horony |
| spline | spline |
| point | pont |
| vertex | csúcspont |
| edge | él |
| face | lap |
| surface | felület |
| plane | sík |
| axis | tengely |
| construction geometry | segédgeometria |
| constraint | kényszer |
| dimension | méret |
| parameter | paraméter |
| configuration | konfiguráció |
| table | táblázat |
| extrude | kihúzás |
| revolve | forgatás |
| sweep | söprés |
| loft | átmenet |
| fillet | lekerekítés |
| chamfer | letörés |
| shell | héj |
| draft | dőlés |
| hole | furat |
| Normal (a hole's fit, between Fine and Coarse) | Közepes, beside Finom and Durva (never *Normál*, the label of the Normal direction; mitcad#5197) |
| thread | menet |
| pattern | minta |
| mirror | tükrözés |
| offset | eltolás |
| split | felosztás |
| combine | egyesítés |
| assembly | összeállítás |
| joint | kapcsolat |
| ground, unground (an occurrence) | rögzít, rögzítés feloldása |
| flexible (an occurrence, a subassembly) | rugalmas |
| sheet metal | lemez |
| drawing | rajz |
| view (a drawing's) | nézet |
| orientation cube | nézetkocka |
| standard view | nézet + irány |
| sheet (a drawing's) | lap |
| drawing symbols | jelek |
| drawing dimensions | méretezés |
| annotation | jegyzet |
| note | megjegyzés |
| geometric tolerance | geometriai tűrés |
| comment | megjegyzés (hozzászólás) |
| bill of materials | darabjegyzék |
| cut list | vágási lista |
| stock (cut list) | alapanyag |
| opening (Build) | nyílás |
| material | anyag |
| material properties | anyagtulajdonságok |
| built-in materials (their names) | beépített anyagok |
| appearance | megjelenés |
| texture | textúra |
| property set | tulajdonságkészlet |
| design policy | tervszabályzat |
| timeline | idővonal |
| Browser | Böngésző |
| Preferences | Beállítások |
| command | parancs |
| command panel | parancspanel |
| AI assistant | MI-asszisztens |
| agent | ügynök |
| chat, conversation | csevegés, beszélgetés |
| model (an AI's) | modell |
| sign in | bejelentkezés |
| API key | API-kulcs |
| configuration (an assistant's) | konfiguráció |
| extension (an assistant's) | bővítmény |
| listener | hallgató |
| cache | gyorsítótár |
| formula | képlet |
| expression | kifejezés |
| parent (component) | szülőkomponens |
| body transfer | testátadás |
| hybrid assembly | hibrid összeállítás |
| snap | illesztés |
| preview | előnézet |
| pick | kiválaszt |
| select | kijelöl |
| navigation | navigáció |
| input bindings | billentyű- és egérhozzárendelések |
| typed (a value) | beírt |
| exit code, exit status | kilépési kód, kilépési állapot |
| web viewer (a project's) | webes megjelenítő |
| layer (DXF, DWG, 3D print) | réteg |
| view cube, orientation cube | nézetkocka |
| root component | gyökérkomponens |
| render environment | renderelési környezet |
| motion study | mozgásvizsgálat |
| update | frissítés |
| report (to the developers) | jelentés |
| render | renderelés |
| print (3D) | 3D nyomtatás |
| printer, process (3D print) | nyomtató, eljárás |
| preset (a slicer's) | előbeállítás |
| print (paper) | nyomtatás |
| tolerance | tűrés |
| export | exportálás |
| stored bodies | tárolt testek |
| recover | helyreállítás |
| library | könyvtár |
| Start, Solid, Build, Make | Kezdőlap, Test, Építés, Gyártás (Solid standing alone, a tab or a kind, is the noun "Test"; "solid body" is "tömör test"; an adjective, Weld's bead or "Solid infill", stays "tömör", mitcad#5068) |
| 3D Print, Laser, CNC | 3D nyomtatás, Lézer, CNC |
| Create, Modify, Inspect, Insert, Select | Létrehozás, Módosítás, Vizsgálat, Beszúrás, Kijelölés |
| Auto | Automatikus |
| Cancel | Mégse |
| member (Build) | tag |
| connector | kötőelem |
| fastener | kötőelem (rögzítő) |
| miter | gérvágás |
| frame (coordinates) | keret |
| joint motion | forgás, csúszás |
| driver, follower | hajtó, követő |
| Machine Elements | Gépelemek |
| gear | fogaskerék |
| pulley | szíjtárcsa |
| bearing | csapágy |
| bore, hub, keyway | furat, agy, reteszhorony |
| mortise and tenon | csap és csaplyuk |
| equal spacing | egyenlő térköz |
| rail | sín |
| section (loft) | metszet |
| relief (sheet metal) | tehermentesítés |
| hem | visszahajtás |
| K-factor | K-tényező |
| stitch, unstitch | összevarrás, szétválasztás |
| patch | folt |
| thicken | vastagítás |
| boss, rib (plastic) | rögzítőoszlop, borda (an ordinary bump stays dudor) |
| Anaglyph 3D | Anaglif 3D |
| suppressed (a feature) | elnyomott |
| pattern instance | másolat |
| helix, coil | csavarvonal, tekercs |
| replay (an import's history) | újrajátszás |
| counterbore, countersink, counterdrill | süllyesztett furat, kúpos süllyesztés, fúrósüllyesztés |
| heat-set insert | hőbesüllyesztett menetes betét |
| nut pocket | anyafészek |
| print bridging (of a hole) | nyomtatási áthidalás |
| stair run, riser, tread | lépcsőkar, előlap, fellépő |
| prime tower (3D print) | tisztítótorony |
| key names | Shift, Ctrl, Alt, Enter |
| navigation bar, toolbar | navigációs sáv, eszköztár |
| node, twist (a flexible item laid through the model) | csomópont, csavarás |
| gravity, let hang, keep shape (a hanging cable) | gravitáció, lógatás, alak megtartása |
| setup (CAM) | beállítás |
| operation (CAM) | művelet |
| toolpath | szerszámpálya |
| stock (CAM) | alapanyag |
| work zero, work offset | munkanullpont, munkaeltolás |
| machine (CNC) | gép |
| tool (CAM) | szerszám |
| flute length | vágóélhossz |
| spindle | orsó |
| feed | előtolás |
| heights, depths (CAM) | magasságok, mélységek |
| entry (CAM) | belépés |
| holding tab | tartófül |
| acknowledge (a warning) | tudomásul vétel |
| toolbar labels | eszköztár-címkék |
| Fill Hole, Bridge (Form) | Furat kitöltése, Áthidalás |
| shared miter | közös gérvágás |
| rip (sheet metal) | felvágás |
| layout (toolbars and menus) | elrendezés |
| along sketch lines (Build) | a vázlatvonalak mentén |
| second direction (sketch pattern) | második irány |
| Manage (the tab), other new tabs and groups | Kezelés |
| sheet process | lemezeljárás |
| bend allowance, bend deduction | hajlítási ráhagyás, hajlítási levonás |
| crease (board) | bigvonal (bigelés) |
| kerf (laser) | vágási rés |
| finger joint | ujjas kötés |
| glue flap | ragasztófül |
| die line | vágóvonal |
| block (sketch) | blokk |
| Break, Split at Point, Blend Curve (sketch) | Megszakítás, Felosztás pontnál, Átmeneti görbe |
| Extend to Meet (sketch) | Meghosszabbítás találkozásig |
| Sheet Parts (the tab) | Lemezek |
| bead (sheet metal) | merevítőborda (a weld's bead: hegesztési varrat; the router bit's bead profile keeps its word) |
| wood joint | faipari kötés |
| Gear Drive | fogaskerékhajtás |
| interference (the inspection), interference check | ütközés, ütközésvizsgálat; a press fit's interference: túlfedés (never *túlméret* for the inspection; mitcad#7949) |
| Replace Component | Komponens cseréje |
| cut sheet (the cut layout), clipboard | szabásterv, vágólap (never the same word, mitcad#4598) |
| flush, in line (Build's alignments) | egy síkban, egy vonalban |
| Finish (Sketch's short label), Finish (Drawing's, a surface finish), fillet weld | Befejezés, Érdesség, sarokvarrat |
| Bead (Sheet Parts' short label under the icon) | Borda (the command keeps Merevítőborda, mitcad#4800) |

### Czech (cs)

Use sentence case and Czech quotation marks („…“). Use the polite
imperative for directions ("Vyberte hranu") and established Czech CAD
terms. Qt numerus entries use three forms (1, 2–4, 0 or 5 and above).

| English | Czech (cs) |
|---|---|
| design | model |
| Normal (a hole's fit, between Fine and Coarse) | Normální, beside Jemné and Hrubé (never *Normála*, the normal vector; mitcad#5197) |
| project | projekt |
| component | komponenta |
| occurrence | výskyt |
| body | těleso |
| feature | operace |
| sketch | náčrt |
| face | stěna |
| edge | hrana |
| constraint | vazba |
| joint (assembly) | sestavová vazba (under its button *Sest. vazba*, never *Vazba* alone, which is the constraint; mitcad#7591); drive: ovládat; animate: animovat; rigid group: tuhá skupina |
| extrude | vysunutí |
| fillet | zaoblení |
| chamfer | zkosení |
| drawing | výkres |
| annotation | poznámka |

### Korean (ko)

Use polite Korean instructions ("모서리를 선택하세요") and short
labels for controls. Keep standard key names and units. Qt numerus
entries use one form, with a counter where the term requires one.

The errors and warnings Message History lists are the model's messages
and the application's texts as these catalogues translate them; nothing
else explains them in Korean (mitcad#4011). `app/tests/model_messages.cpp`
checks the Korean model messages, as the Japanese and Chinese ones, for
English words left in them (names, units and axis letters are values,
not words). The log keeps the model's English and numbers each entry as
the history row's tooltip does (`Message log entry <n>`), so the Korean
text a user reports is found beside it; `tools/ui-scripts/language-ko.mitcad-ui`
checks a refused command's Korean error in the band, the history and the
log. Korean text in the chat panel is the user's and the agent's own:
`tools/ui-chat-hangul-test.py` checks that it passes unchanged both ways.

| English | Korean (ko) |
|---|---|
| design | 설계 |
| Normal (a hole's fit, between Fine and Coarse) | 보통, beside 정밀 and 거침 (never 법선, the normal vector; mitcad#5197) |
| project | 프로젝트 |
| component | 구성요소 |
| occurrence | 인스턴스 |
| body | 바디 |
| feature | 피처 |
| sketch | 스케치 |
| face | 면 |
| edge | 모서리 |
| constraint | 구속조건 |
| extrude | 돌출 |
| fillet | 필렛 |
| chamfer | 모따기 |
| drawing | 도면 |
| annotation | 주석 |

### European Portuguese (pt_PT)

Qt 6.12 ships a legacy `qt_pt_PT.qm` without some current standard-dialog
keys. When `qtbase_pt_PT.qm` is unavailable, the build packages the legacy
catalogue and the replacements and additions in `qt_dialogs_pt_PT.ts` as
a single `qtbase_pt_PT.qm`. Installations without either Qt catalogue
get the dialog strings from the supplement. Update the supplement when
a Qt upgrade changes the file-dialog or standard-button keys.

Use Portuguese as written in Portugal, with sentence case and infinitives
for commands. Use ficheiro, ecrã, guardar, eliminar and utilizador. Use
`a` with the infinitive for progress messages (`A guardar…`) and keep
command names consistent in help text. Qt uses the singular form for one
and the plural form for zero and the other counts.

| English | European Portuguese (pt_PT) |
|---|---|
| design | modelo |
| Normal (a hole's fit, between Fine and Coarse) | Médio, beside Fino and Grosso (never *Normal*, the label of the Normal direction; mitcad#5197) |
| project | projeto |
| component | componente |
| occurrence | ocorrência |
| body | corpo |
| feature | operação |
| sketch | esboço |
| face | face |
| edge | aresta |
| constraint | restrição |
| extrude | extrusão |
| fillet | arredondamento |
| chamfer | chanfro |
| drawing | desenho |
| annotation | anotação |
| file | ficheiro |
| missing file | ficheiro em falta |
| save | guardar (command), gravação (operation) |
| read-only | só de leitura |
| project settings | definições do projeto |
| share | partilhar |
| manager (project role) | gestor |
| sign in | iniciar sessão |
| record a version | registar uma versão |
| timeline | cronologia |

### Bulgarian (bg)

Use Bulgarian Cyrillic and sentence case. Address the user with the
polite plural imperative ("Изберете ръб"). Qt uses two numerus forms.

| English | Bulgarian (bg) |
|---|---|
| design | модел |
| Normal (a hole's fit, between Fine and Coarse) | Нормално, beside Фино and Грубо (never *Нормала*, the normal vector; mitcad#5197) |
| project | проект |
| component | компонент |
| occurrence | екземпляр |
| body | тяло |
| feature | операция |
| sketch | скица |
| face | стена |
| edge | ръб |
| constraint | ограничение |
| joint (assembly) | съединение, also Drive Joint, Joint Origin, As-Built Joint: Задвижване на съединение, Начало на съединението, Съединение в текущото положение (never *става*, which is also "becomes"; mitcad#7592) |
| motion study | изследване на движението |
| extrude | екструдиране |
| fillet | закръгляне |
| chamfer | фаска |
| drawing | чертеж |
| annotation | анотация |
| interference (the inspection) | пресичане: Interference: Пресичания, an interference check: проверка за пресичания; a press fit's interference: стегнатост (never *стегнатост* for the inspection; mitcad#7949) |

### Romanian (ro)

Use sentence case, polite instructions ("Selectați o muchie") and the
comma-below letters ș and ț. Supply all three Romanian Qt numerus forms.

Qt 6.12 does not ship a Romanian Qt Base catalogue. The build uses
`app/translations/qt_dialogs_ro.ts` to generate `qtbase_ro.qm` for standard
file dialogs and their buttons when Qt's own `qtbase_ro.qm` is absent.
Package and language start checks use the same catalogue name in both cases.

| English | Romanian (ro) |
|---|---|
| design | model |
| Normal (a hole's fit, between Fine and Coarse) | Mediu, beside Fin and Grosier (never *Normal*, the label of the Normal direction; mitcad#5197) |
| project | proiect |
| component | componentă |
| occurrence | instanță |
| body | corp |
| feature | operație |
| sketch | schiță |
| face | față |
| edge | muchie |
| constraint | constrângere |
| extrude | extrudare |
| fillet | racordare |
| chamfer | teșire |
| drawing | desen |
| annotation | adnotare |
| interference (the inspection) | interferență; a press fit's interference: strângere (never *strângere* for the inspection; mitcad#7949) |

### Croatian (hr)

Use sentence case and polite instructions ("Odaberite brid"). Supply
all three Croatian Qt numerus forms, including the exceptions for 11–14.

| English | Croatian (hr) |
|---|---|
| design | model |
| Normal (a hole's fit, between Fine and Coarse) | Normalno, beside Fino and Grubo (never *Normala*, the normal vector; mitcad#5197) |
| project | projekt |
| component | komponenta; subcomponent: potkomponenta (never *sastavnica*, the bill of materials; mitcad#7592) |
| bill of materials | sastavnica |
| motion study | studija gibanja (never *analiza gibanja*; mitcad#7592) |
| occurrence | instanca |
| body | tijelo |
| feature | operacija |
| sketch | skica |
| face | ploha |
| edge | brid |
| constraint | ograničenje |
| extrude | izvlačenje |
| fillet | zaobljenje |
| chamfer | skošenje |
| drawing | crtež |
| annotation | napomena |
| interference (the inspection) | preklapanje; a press fit's interference: preklop (never *preklop* for the inspection; mitcad#7949) |

### Greek (el)

The pinned Qt does not ship a Greek QtBase catalogue. MitCad builds
`qt_dialogs_el.ts` into `qtbase_el.qm` for the standard file dialog and
its buttons, preserving their Qt contexts and lookup keys. A catalogue
provided by the build's Qt installation takes precedence.

Use monotonic Greek, sentence case and polite instructions
("Επιλέξτε μια ακμή"). Qt uses two numerus forms.

| English | Greek (el) |
|---|---|
| design | μοντέλο |
| Normal (a hole's fit, between Fine and Coarse) | Κανονικό, beside Λεπτό and Χονδρό (never *Κάθετα*, the normal direction; mitcad#5197) |
| project | έργο |
| component | εξάρτημα |
| occurrence | παρουσία |
| body | σώμα |
| feature | λειτουργία |
| sketch | σκίτσο |
| face | έδρα |
| edge | ακμή |
| constraint | περιορισμός |
| joint (assembly) | σύνδεσμος; Drive Joint: Οδήγηση συνδέσμου (οδήγηση, never *κίνηση*, which is Animate and motion; mitcad#7591) |
| extrude | εξώθηση |
| fillet | στρογγύλευση |
| chamfer | λοξότμηση |
| drawing | σχέδιο |
| annotation | σημείωση |
| Joints folder; As-Built Joint; Animate Joint | Σύνδεσμοι; Σύνδεσμος στην τρέχουσα θέση (its button: Τρέχων); Κίνηση συνδέσμου. *Άρθρωση* is a hinge (a control surface, a fold), never an assembly joint; a wood or weld joint is ένωση or σύνδεση (mitcad#7592) |


### Dutch (nl)

Use neutral Standard Dutch for both the Netherlands and Belgium. Use sentence
case, infinitives for command labels, and the imperative for instructions
("Selecteer een rand"). Qt uses the singular form for one and the plural form
for zero and the other counts.

| English | Dutch (nl) |
|---|---|
| design | ontwerp |
| Normal (a hole's fit, between Fine and Coarse) | Middel, beside Fijn and Grof (never *Normaal*, the label of the Normal direction; mitcad#5197) |
| project | project |
| component | component |
| occurrence | instantie |
| body | volume |
| feature | bewerking |
| sketch | schets |
| face | vlak |
| surface | oppervlak |
| edge | rand |
| vertex | hoekpunt |
| profile | profiel |
| plane | vlak |
| axis | as |
| constraint | beperking |
| dimension | maat |
| parameter | parameter |
| extrude | extruderen |
| revolve | omwentelen |
| sweep | langs een pad vegen |
| loft | overgang maken |
| fillet | afronden |
| chamfer | afschuinen |
| drawing | tekening |
| annotation | annotatie |
| sheet metal | plaatwerk |
| assembly | assemblage |
| join (operation) | samenvoegen |
| joint (assembly) | verbinding |
| preferences | voorkeuren |
| command search | opdrachten zoeken |
| bill of materials | stuklijst |
| toolpath | gereedschapsbaan |
| turning (lathe) | draaien; Turn Facing, Turn Roughing, Turn Finishing: vlakdraaien, voordraaien, nadraaien; Grooving: insteken; Parting Off: afsteken; Threading: draadsnijden (never "draai", rotating; mitcad#4876) |
| shot (Render workspace) | opname; Pick Up: Uiterlijk overnemen; Frame (the stage): Kader (never *schot*, a gunshot; mitcad#4876) |
| orientation cube | oriëntatiekubus; its faces, in capitals: VOOR, ACHTER, LINKS, RECHTS, BOVEN, ONDER (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| construction (geometry) | constructie (never *bouw*, building works; mitcad#5062) |
| blend (curve, surface) | aansluiting: Aansluitcurve, Aansluitoppervlak (never *mengsel*, a mixture; mitcad#5062) |
| fair (a surface) | gladstrijken: Oppervlak gladstrijken (never *eerlijk*, honest; mitcad#5062) |
| plane (geometry) | vlak (never *vliegtuig*, an aircraft; mitcad#5062) |
| rest machining; router (CNC) | restbewerking; frezen: Router Edge: Randfrezen (never a network router; mitcad#5062) |
| hem; relief (sheet metal) | omslag; uitsparing: Buiguitsparing, Hoekuitsparing (mitcad#5062) |
| hatching; datum (drawing) | arcering; referentie: Datum Label: Referentielabel (mitcad#5062) |
| tool crib (CAM) | gereedschapsmagazijn, short *magazijn* once the context is clear: Tool Cribs: Gereedschapsmagazijnen; Add to Crib: Aan gereedschapsmagazijn toevoegen; Remove from Crib: Uit gereedschapsmagazijn verwijderen; Update from Crib(…): Bijwerken vanuit gereedschapsmagazijn(…); Build from Cribs(…): Samenstellen uit gereedschapsmagazijnen(…); Crib only: Alleen in magazijn (never *wieg*, *kribbe*, *babybedje*, a cradle or manger, nor *gereedschapsbed*, *-wagen*, *-bank*, *-bak*, *-voorraad*; mitcad#5146) |
| router; router bit (CNC) | the machine: portaalfrees (Router: Portaalfrees; "a setup on a router": een opspanning op een portaalfrees); the machine a Router Edge sits on: freesmachine; router bit: frees, as a tool type and the Router Edge's cutter: profielfrees (Router bit: Profielfrees); Router Edge: Randfrezen, in running text *Randfrezen-bewerking*. (never *router*, a network router, nor *routerbeetje* or *bit*; mitcad#5146) |
| router bit profiles | Roundover: Randafronding; Cove: Holle lijst; Ogee: Ojief; Bead: Kraal; Chamfer: afschuining; Straight: recht; Dovetail: Zwaluwstaart (never *zwanenstaart*, a swan's tail; mitcad#5146) |
| board feet (Build cut lists) | board feet, kept as the unit name; Board Feet: Board feet; Volume (board feet): Volume (board feet) (Dutch has no established name for the unit; never *plankvoeten*; mitcad#5146) |
| Flare V, Flare Bevel (weld types) | V-naad met ronde flanken; Halve V-naad met ronde flank, in the pattern of V Butt: V-naad, Bevel Butt (Half V): Halve V-naad (no English left; mitcad#5146) |
| Flex (the tool and what it lays) | Flex, kept as the tool's name; strip: strook; hose: slang; wire: draad (mitcad#5146) |
| setup (CAM) | opspanning, as New Setup: Nieuwe opspanning (never *setup*, *installatie*, *opstelling*; mitcad#5146) |
| clearing, peck, plunge (CAM) | uitruimen; stapsgewijs (boren); invalbeweging (never *opruimen*, *wissen*, *pecks*, *dieptepunten*; mitcad#5146) |
| solid (noun); surface body; mesh body | vast volume; oppervlaktevolume; meshvolume (never *solide* as a noun, *lichaam*, *oppervlaktelichaam*, *gaaslichaam*, *body*; mitcad#5146) |
| planar face, flat face | plat vlak (never *vlak vlak*, *vlak oppervlak*; mitcad#5146) |
| conic | kegelsnede (never *kegel*, a cone; mitcad#5146) |
| wall (of a part or sheet) | wand (never *muur*, a building's wall; mitcad#5146) |
| sheet (sheet metal); bend (noun) | plaat; buiging (never *vel*, *blad*, *bocht*; mitcad#5146) |
| Fine, Coarse (a hole's fit; Stock Detail) | Fijn, Grof (never *Goed*, "good"; mitcad#5195) |
| Unisolate; Library tool gone (a crib's status) | Isolatie opheffen (never *Niet geïsoleerd*, a state); Niet meer in bibliotheek; Library Tool: Bibliotheekgereedschap (mitcad#5151) |
| dovetail (wood joints); Coil; pitch | zwaluwstaart: Through, Half-Blind, Sliding Dovetail: Doorgaande, Halfblinde, Schuifzwaluwstaart (never *zwanenstaart*, a swan's tail); Coil: Spiraalveer (never *Spoel*); pitch: spoed (never *toonhoogte*, a musical pitch; mitcad#5151) |
| gear types; Facing (constraint orientation) | Spur, Helical: Recht, Schuin; Bevel: Kegelwiel; Bevel Pair: Kegelwielpaar (never *Afschuinen*); Facing: Naar elkaar toe (never *Vlakfrezen*, face milling; mitcad#5151) |
| stock (CAM); Stock Detail | ruw materiaal; Stock Detail: Detailniveau ruw materiaal (Coarse, Normal, Fine: Grof, Normaal, Fijn); the advice names the menu as Weergave ▸ Detailniveau ruw materiaal ▸ Fijn (never *voorraad*, an inventory; mitcad#5198) |
| stock (cut list); the stock in CAM texts | ruw materiaal (het ruwe materiaal) in every CAM and cut-list text: stock sheet: plaat ruw materiaal; stock length: lengte ruw materiaal (Stock Lengths: Lengtes ruw materiaal); stock piece: stuk ruw materiaal; stock bar: staaf ruw materiaal; stock top, bottom: bovenkant, onderkant van het ruwe materiaal; the labels keep *ruwdeel-*: Stock Material, Stock Body, Stock Bore, Stock Offset, Stock Contours: Ruwdeelmateriaal, Ruwdeelvolume, Ruwdeelboring, Ruwdeeloffset, Ruwdeelcontouren; Stock to Leave: Overmaat; a supplier's stock stays *op voorraad*; the turning field Plunge: Insteken, Don't plunge: Niet insteken (never *voorraad*, an inventory, *uitgangsmateriaal*, *stock* or *blank* for the stock; mitcad#5354) |
| cutters (CAM) | Flat end mill: Vlakke eindfrees; Ball end mill: Kogelfrees; Bull nose end mill: Radiusfrees; Face mill: Vlakfrees; Chamfer mill: Afschuinfrees; Tapered mill: Conische frees; Slot mill: Sleuffrees; Dovetail mill: Zwaluwstaartfrees; Lollipop mill: Lollyfrees; Thread mill: Draadfrees; Engraving cutter: Graveerfrees (never *molen*, a windmill or grain mill; W-772) |
| Retarget; Open (a to-do's filter) | Herkoppelen; Open (never *Openen*, the command; W-772) |
| Library Manager; feed (CAM) | Bibliotheekbeheerder; voeding (never English *Feed*; W-772) |
| grain (wood, a panel, a sheet) | nerf: Grain Direction: Nerfrichting; Along the grain: Langs de nerf (never *korrel*, a granule; W-970) |
| Flush (a weld's contour, beside Convex and Concave) | Vlak (never English *Flush*; W-970) |
| Edit Lock; Release Edit Lock | Bewerkingsvergrendeling; Bewerkingsvergrendeling vrijgeven (never *Bewerken vergrendelen*, to lock, the opposite; W-978) |
| Release Plane, Release from Plane (3D sketch) | Vlak loskoppelen, Loskoppelen van vlak (W-978) |
| Press Fit; Faceted Solid | Perspassing (never *Druk op Fit*, press the button Fit); Gefacetteerd vast volume, beside Herkend vast volume (never *geslepen*, a cut gem; W-978) |

### Irish (ga)

Use standard Irish (An Caighdeán Oifigiúil), sentence case and direct
instructions in the singular imperative (*Roghnaigh ciumhais*). Use
the fada in labels and keep keys, units and formats as written in
English. Qt selects three numerus forms for 1, 2 and all other counts.
Where a range would require different initial mutations in Irish, use
a count label (*Ciumhaiseanna: %n*) or a phrase that can take the number
without a mutation (*%n ar fad*).

Qt's pinned build has no Irish QtBase catalogue. The file
`qt_dialogs_ga.ts` supplies file-dialog labels and standard buttons
under Qt's own contexts. The build uses a Qt-provided catalogue if
one is available.

| English | Irish (ga) |
|---|---|
| design | dearadh |
| Normal (a hole's fit, between Fine and Coarse; Stock Detail) | Meánach, beside Mín and Garbh (never *Normálach*, the label of the Normal direction; mitcad#5197) |
| project | tionscadal |
| component | comhpháirt |
| occurrence | ásc |
| body | corp |
| feature | gné |
| sketch | sceitse |
| face | aghaidh |
| edge | ciumhais |
| joint (timbers, frame profiles, panels, sheets, welded parts, pipes, threads) | siúnta (an siúnta, an tsiúnta, na siúntaí), apart from the assembly joint, *alt*: Wood Joint: Siúnta adhmaid; Finger Joint: Siúnta méar; Box, Shelf, Corner Joint: Siúnta bosca, seilfe, cúinne; Joint Depth: Doimhneacht an tsiúnta; Joint Edges: Ciumhaiseanna an tsiúnta (never *comhpháirteach*, shared, nor *comhpháirt*, a component; mitcad#7603). The gear drive's Housing Joint is an assembly joint: Alt na cásála |
| kinds of wood and frame joint | Dado: Eitre trasna; Rabbet: Ráibéad; Tongue and Groove: Teanga agus eitre; Butt: Bunalt; Miter: Mítéar (mitered: mítéaraithe; Miter Spline, Key: Teanga, Eochair mhítéir); Dovetail: Déadalt (Through, Half-Blind, Sliding: treáite, leathcheilte, sleamhnáin; the dovetail bit and mill: giotán, muileann déadach); Half Lap, Cross Lap: Leathalt, Leathalt crosach; Housing: Cuas; Notch: Eang; Bridle: Béalalt; Mortise and Tenon: Moirtís agus tionúr; Loose Tenon: Tionúr scaoilte; Dowel: Dual; Biscuit: Briosca; Pocket Hole: Poll póca; Scarf: Scarbhalt; on the bisector: ar an déroinnteoir (never *Dísle*, a die or a dice, *Rabat*, the city, *rabóid*, *Feiralt*, *Fianán*, *mítir*, *leathfhorluí*, *teanón* or the English word; mitcad#7609, mitcad#7634, mitcad#7728) |
| weld; weld symbol | táthú (an táthaithe, na táthuithe); siombail táthúcháin; fillet weld: táthú filléadach; butt weld: táthú ceann le ceann (V Butt: Táthú ceann le ceann V); groove, spot, seam, stake weld: táthú eitre, spot-táthú, táthú uama, táthú treáite; plug or slot weld: táthú poill nó sliotáin; back, field weld: táthú cúil, táthú láithreáin; Weld Tolerance: Lamháltas táthaithe (never *weld* or *Geall*, a promise; mitcad#7609) |
| pitch | céim (an chéim, na céime, céimeanna): of a thread, a helix, a tap, a propeller's blade, a gear's, pulley's or rack's teeth and a row (Row, Spot, Custom Pitch: Céim na sraitheanna, na spotaí, shaincheaptha); pitch diameter, circle, line, angle: trastomhas céime, céimchiorcal, céimlíne, céimuillinn; a roof's: claonadh (Mono-pitch: Claonadh amháin); a view's and an aircraft's: tuargaint (never *páirc*, a field, *pas*, *phíts* or *píosa*; mitcad#7614) |
| groove; seam | eitre (an eitre, na heitre, eitrí), in turning eitriú, uirlis eitrithe; uaim (an uaim, na huama, uamanna): Corner Seam: Uaim chúinne; Seam Point: Pointe uama; Scarf seam (print settings): Uaim scarbhailt, scarf length, gap, steps: fad, bearna, céimeanna scarbhailt (never *groove*, *grópa*, *seam* or *scarf*; mitcad#7614) |
| rip; bead (sheet metal) | sracadh (an tsractha; rip edge: ciumhais sractha); iomaire (an t-iomaire, iomairí); the router bit's bead: feirbín (never *rip*, *bead*, *scoilt* for a rip or *coirnín*, a jewel; mitcad#7614) |
| casework; cabinet | obair chaibinéid (its button: Caibinéid); caibinéad; shelf pin: pionna seilfe; hinge: inse, insí (Living Hinge: Inse Sholúbtha); drawer slide: sleamhnán tarraiceáin (never *cás-obair*, a social worker's, nor *comh-aireacht*, a government's; mitcad#7614) |
| vertex | rinn |
| curve | cuar |
| end mill; its kinds | muileann deiridh (an mhuilinn deiridh, muilte deiridh): flat: comhréidh; ball: liathróide; bull nose: le ga cúinne; in a list: muileann deiridh comhréidh, liathróide nó le ga cúinne (never *muileann deireadh*, *maol*, blunt, nor *srón tairbh*, a bull's nose; mitcad#7631) |
| the other milling tools | chamfer mill: muileann maolaithe ciumhaise (an mhuilinn mhaolaithe ciumhaise); engraving cutter: gearrthóir greanta; tapered mill: muileann barrchaolaithe; slot mill: muileann sliotán; radius mill: muileann ga; lollipop mill: muileann liathróide le muineál; dovetail mill: muileann déadach (the joint: déadalt); thread mill: muileann snáithe; cutter: gearrthóir, Cutter's Walls: Ballaí an ghearrthóra (never *cutter* or *lollipop*; mitcad#7631) |
| set screw | scriú socraithe, plural scriúnna socraithe: Set Screw Count, Size, Position: Líon, Méid, Suíomh na scriúnna socraithe (never *Socraigh*, set the …; mitcad#7631) |
| Side | Taobh: Side 1: Taobh 1; Near, Far Side: Taobh gar, Taobh thall; Sketch Side: Taobh na sceitse; Side Margin: Corrlach taoibh (never *Leathanach*, a page; mitcad#7631) |
| Start Offset | Fritháireamh Tosaigh (mitcad#7631) |
| Translate (a move); Translate Along | Bog go líneach; Bog feadh treo (never *Aistrigh*, translate a text; mitcad#7631) |
| Sketch Fillet; Sketch Chamfer | Slánú sceitse; Maolú sceitse; a message that names the command names it so (never *Comhad Sceitse*, a sketch file; mitcad#7631) |
| surface | dromchla |
| plane | plána |
| axis | ais |
| constraint | srian |
| joint (assembly) | alt; Joint Origin: Bunphointe an ailt; Drive Joint: Tiomáin an t-alt (never *tiomántán*, a disk drive; mitcad#7591) |
| dimension | toise |
| extrude | easbhrúigh |
| fillet | slánaigh an chiumhais |
| chamfer | maolaigh an chiumhais |
| bend (sheet metal, a board); its fields | lúb (an lúb, na lúibe, lúba, gen. pl. lúb); the command and a field's bend: lúbtha: Bend Line: Líne lúbtha; Bend Radius: Ga lúbtha; Own Bend Radius: Ga lúbtha féin; Bend Edges: Ciumhaiseanna lúbtha; Bend Order: Ord lúbtha; Bend Notes: Nótaí lúbtha; Bend Allowance, Deduction: Liúntas, Asbhaint lúbtha; Bend Table: Tábla lúb (Export Bend Table: Easpórtáil an tábla lúb); Double Bend: Lúb dhúbailte; Across Bends: Trasna na lúb; Trim to Bend: Bearr go dtí an lúb; a formed bend: lúb mhúnlaithe (never *Bend* or *Ga an Chuardaigh*, the search's radius; mitcad#7635) |
| relief (a sheet's cut at a bend or a corner) | faoiseamh (an faoiseamh, an fhaoisimh, faoisimh): Bend Relief: Faoiseamh lúbtha; Corner Relief: Faoiseamh cúinne (its button: Faoiseamh); Relief Depth, Width, Size: Doimhneacht, Leithead, Méid an fhaoisimh; the raised relief of a print: rilíf (never *Faoiseamh Bend*; mitcad#7635) |
| lofted flange | feire idir phróifílí (an fheire, na feire idir phróifílí; its button: Feire idir ph.); its facet: faicéad; die formed: múnlaithe le dísle (never *flange lofted*, nor *bás*, death, for a die; mitcad#7635) |
| hem; Rest Machining | Fáithim (never *Baile*, a town); Meaisíniú fuílligh (its button: Fuílleach) (never *An chuid eile*, the other part; mitcad#7635) |
| timber framing members | stud: stoda (stodaí); joist: giarsa (an ghiarsa, giarsaí, na ngiarsaí); rafter: rachta (rachtaí); header: lindéar (an lindéir, lindéir), header joist: giarsa lindéir (never *ceanntásc* or *ceannteideal*, a text's header and title); trimmer: the member's name with frámála: stoda frámála, giarsa frámála (never *bearrtha*, which is Trim's); cripple stud: stoda gearr; king stud: rístoda; rim joist: giarsa imill (never *imlíne*, an outline); tail joist: giarsa eireabaill; plate: pláta (pláta bun, pláta barr); blocking: blocáil (sraith bhlocála); ridge board: clár mullaigh; sill: leac; ceiling: síleáil (never *uasteorainn*, an upper limit); load-bearing: ag iompar ualaigh; spliced: scarshiúntaithe; how walls meet: Ceann le ceann (Butt), Plátaí ar rádal (Lapped plates), Díreach (Straight) (mitcad#7703) |
| drawing | líníocht |
| annotation | anótáil |
| assembly | cóimeáil |
| flange | feire, feminine (an fheire, na feire, feirí, na bhfeirí): Flanges: Feirí; Flange Diameter, Thickness: Trastomhas, Tiús na feire; Flanged Hole: Poll le feire; Contour Flange: Feire chomhrianta; Swept Flange: Feire scuabtha; a base flange: bunfheire; a sheet flange: feire bileoige; Matching Flange, Gasket and Bolts and a bearing's flange are a feire too (never *flange*, *flanse* nor *Feiri*; mitcad#7639) |
| facet; Faceted Solid | faicéad, plural faicéid: Facets: Faicéid; Facets By: Faicéid de réir; a flat facet: faicéad cothrom; Soladach faicéadach (never *aicearra*, a shortcut, nor *gné*, a feature; mitcad#7639) |
| counterbore, countersink, counterdrill (a hole's) | frith-tholladh (an fhrith-thollta), frithdhoirteadh (an fhrithdhoirte), frithdhruileáil (na frithdhruileála): Counterbore Depth: Doimhneacht an fhrith-thollta; Countersink Angle: Uillinn an fhrithdhoirte; a countersunk hole: poll frithdhoirte; the cutters: Frith-tholltóir, Frithdhoirteoir (never *cuntarbhore*, *contrapholl* nor *cuasú*; mitcad#7639) |
| loft | aistriú idir próifílí, in short an t-aistriú; the command: Aistrigh idir próifílí (its button: Idir próifílí); Surface Loft: Aistrigh dromchla idir próifílí (its button: Dromchla ph.); a loft's section: trasghearradh (never *loft*, *áiléar*, an attic, nor *Uasteorainn*, an upper limit; mitcad#7639) |
| turning (lathe) | deileadh; Turn Facing, Turn Roughing, Turn Finishing: deileadh aghaidhe, garbhdheileadh, deileadh críochnaithe; Grooving: eitriú; Parting Off: scoitheadh; Threading: snáithiú (never *rothlaigh* or *cas*, rotating; mitcad#4876) |
| hem; unfold; refold; punch (sheet metal) | fáithim (an fháithim, na fáithime, fáithimí), its forms Comhréidh, Oscailte, Deoir, Rollta, Rópa, Dúbailte; Dífhill (an Dífhill; the act: dífhilleadh; unfold equation: cothromóid dífhillte), whose variables `thickness`, `radius` and `angle` stay as typed; Athfhilleadh; Puinseáil (an phuinseáil, na puinseála; punched form: foirm phuinseáilte) (never *Baile*, a home, *hem*, *Unfold*, *Refold* or *punch*; mitcad#7616) |
| gear; its kinds; mesh | giar (an ghiair, giaranna), apart from *fearas*, an aircraft's landing gear: spur: spoir; helical: héiliciúil; herringbone: cnámh scadáin; bevel: beibhil; crown: corónach; ring: fáinne; lantern: laindéir; cycloidal, hypocycloid: cioglóideach, hipeacioglóideach; driver, follower gear: giar tiomána, tiomáinte; pinion: piniún; rack: raca; mate: comhghiar; mesh: greamaíonn i, the mesh: greamú; backlash: imirt na bhfiacla; profile shift: aistriú próifíle; helix angle: uillinn na héilice (never *mogalra*, a computer's network or a mesh body, *amhrán*, a song, nor *héileacaptar*, a helicopter; mitcad#7616) |
| worm; worm wheel; starts; lead angle | péist (an phéist, na péiste), the trade's own word; roth péiste; Worm Drive: Tiomáint phéiste; throated: le scornach; Starts: Líon na dtosuithe; uillinn chun cinn (never *worm*, nor *luaidhe*, the metal lead; mitcad#7616) |
| bearing; raceway; race | imthaca (an t-imthaca, an imthaca, imthacaí); rian rollta; rása (an rása istigh, an rása seachtrach); Bearing Load: Ualach imthaca (never *bearing* or *raceway*; mitcad#7616) |
| Fixed; Rest | Seasta; a report that is mended: Ceartaithe; the plastic Rest: Taca (rest's: an taca); a joint's or a constraint's: fosadh (Rest Value, Position, Angle: Luach, Suíomh, Uillinn fosaidh) (never *Fágtha*, left over, nor *eile*, other; mitcad#7616) |
| Router Edge; router bit | Ciumhais an Ródaire (its button: Ródaire; Router Edge Milling: Muilleáil Chiumhais an Ródaire); giotán ródaire (never *Edge Router*; mitcad#7616) |
| fit clearance; shaft angle; mesh with; mesh angle | Imréiteach oiriúna; Uillinn seafta; Greamaíonn i; Uillinn ghreamaithe (never *Oiriúnaigh*, adjust, nor *mogalra*, a net; mitcad#7622) |
| rolling circle; eccentricity; lobe; hub | ciorcal rollta: Addendum, Dedendum Rolling Circle: Ciorcal rollta aguisín, fréimhe; éalárnacht (an éalárnacht, na héalárnachta; an eccentric cone: cón éalárnach); lóba, plural lóbaí (Lobes, a count: Líon na lóbaí); mol (an mhoil) (never *eisceachtúlacht*, being exceptional, *dedendum* or *lobes*; mitcad#7622) |
| contact set | tacar teagmhála, plural tacair teagmhála (its button: Teagmháil) (never *Socraigh Teagmháil*, set a contact; mitcad#7622) |
| Flip | Iompaigh, with what it turns: Iompaigh X, an taobh, treo 2; flipped: iompaithe; the noun: iompú, iompuithe; a text that quotes the control quotes Iompaigh (never *Smeach*, a flick of the fingers, nor *Smeartha*, smeared; mitcad#7622) |
| emboss | Cabhradh (an cabhradh, an chabhartha) (never *Cabhraigh* or *cabhrú*, help; mitcad#7622) |
| Corner Chamfer | Maolú Cúinne (an mhaolaithe cúinne) (never *Bevel Corner*; mitcad#7622) |
| kerf; Kerf Cuts; Kerf Bend | the width a cut takes away: leithead an ghearrtha (Kerf: Leithead an ghearrtha); the slot cut into a board: scoilt, plural scoilteanna (Kerf Width: Leithead na scoilte; Kerf Angle: Uillinn na Scoilte); Kerf Cuts: Scoilteanna Gearrtha (its button: Scoilteanna); Kerf Bend: Lúb le scoilteanna gearrtha (its button: Lúb scoilte) (never *kerf*; mitcad#7622) |
| face mill; rest machining | muileann aghaidhe; Meaisíniú fuílligh (its button: Fuílleach), in a sentence an meaisíniú fuílligh (never *an chuid eile*, the other part; mitcad#7622) |
| shot (Render workspace) | seat, plural seatanna; Pick Up: Tóg an chuma (never *lámhaigh*, a gunshot; mitcad#4876) |
| orientation cube | ciúb treoshuímh; its faces, in capitals: TOSACH, CÚL, CLÉ, DEIS, BARR, BUN (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| Fine, Coarse (a hole's fit; Stock Detail) | Mín, Garbh (never *Críochnaithe*, "finished"; mitcad#5195) |
| Stock Detail (Simulate's Display menu) | Mionsonraí an Stoic (Coarse, Normal, Fine: Garbh, Normálach, Mín); the advice names the menu as Taispeáint ▸ Mionsonraí an Stoic ▸ Mín (mitcad#5198) |
| As-Built Joint; Animate Joint | Alt mar atá tógtha; Beoigh an t-alt (never *comhpháirteach*, shared; mitcad#7592) |
| motion; motion study; motion link | gluaiseacht; staidéar gluaiseachta; nasc gluaiseachta (never *tairiscint*, an offer); free motion: gluaiseacht shaor (never *saor in aisce*, free of charge; mitcad#7592) |
| Kind (a field) | Cineál (never *Mac*, a son, nor *Leanbh*, a child; mitcad#7634) |
| screw (its fields) | scriú: Screw Standard, Screw Diameter: Caighdeán an scriú, Trastomhas an scriú (the genitive after the noun, never *Scriú Caighdeán*; mitcad#7634) |
| chamfer (its fields) | maolú: Chamfer Size, Angle, Width, Type: Méid, Uillinn, Leithead, Cineál an mhaolaithe; Chamfer Ends: Foircinn mhaolaithe; Corner Chamfer: Maolú cúinne; 2D Chamfer: Maolú 2T (never *Bevel*; mitcad#7634) |
| housing (a gear's, a spindle's); Housing Joint | cásáil; Alt na cásála (never *tithíocht*, houses to live in; mitcad#7634) |
| Tear, Teardrop (sheet metal) | Stróiceadh, Deoir; Legacy Tear Slot: Seansliotán stróicthe (mitcad#7634) |
| suppress, unsuppress, suppressed | cuir faoi chois, cealaigh an cur faoi chois, faoi chois: Suppress When…: Cuir faoi chois nuair… (never *bain*, remove, *scriosta*, deleted, *bainte*, removed, nor *díchumasaithe*, disabled; mitcad#7634) |
| a transform's translation and rotation | aistriú agus rothlú (never *aistriúchán*, a text's translation, nor *uainíocht*, taking turns; the translation report of a converted file stays tuarascáil aistriúcháin; mitcad#7634) |
| trim (Trim, its results and tools) | bearr; the noun bearradh, its genitive bearrtha; trimmed: bearrtha; to be trimmed: le bearradh; Trimming Tool: Uirlis bhearrtha; Trim to Bend: Bearr go dtí an lúb; trailing zeros are removed: Bain na nialais dheiridh (never *Baile Átha Troim*, the town of Trim; mitcad#7695) |
| flip (Flip, flipped) | iompaigh; the noun iompú; flipped: iompaithe; Flip Side: Iompaigh an taobh (never *smeach*, a flick, which is only the snap fit's: alt smeach; mitcad#7695) |
| Links (the page of Preferences); MitCad Cloud links | Naisc (never *Clé*, the left side); naisc MitCad Cloud: Open MitCad Cloud links: Oscail naisc MitCad Cloud (W-953) |
| article (a supplier's); Supplier Articles | earra, plural earraí; Earraí Soláthraí, the window as its button (never *alt*, a joint, nor *airteagal*, an article of a law; W-953) |
| along the grain (wood, a panel, a sheet) | feadh na gráine: Along the grain: Feadh na gráine, beside Grain Direction: Treo na gráine (never *chomh maith leis an*, as well as; W-975) |

### Latvian (lv)

Use sentence case, Latvian diacritics and the polite plural imperative in
instructions ("Atlasiet malu"). Use short infinitives for actions and keep
the noun forms consistent across modeling, drawings and machining. Qt
chooses singular for a count ending in 1 except 11, plural for other
positive counts and a separate form for zero. Use the genitive plural with
zero where the count directly qualifies a noun.

| English | Latvian (lv) |
|---|---|
| design | modelis |
| Normal (a hole's fit, between Fine and Coarse) | Normāls, beside Smalks and Rupja (never *Normāle*, the normal vector; mitcad#5197) |
| project | projekts |
| component | komponents |
| occurrence | eksemplārs |
| body | ķermenis |
| solid body | ciets ķermenis |
| feature | modelēšanas darbība |
| sketch | skice |
| file | fails (masculine: fails, faila, failam, failu, failā; faili, failu, failiem, failus, failos; agreeing words masculine: jauns fails, saglabātais fails, kurš fails, tas) (the catalogues use fails about 1400 times; never *datne*; mitcad#5146) |
| face | skaldne (solid boundary), virsmas laukums (surface patch) |
| edge | mala |
| vertex | virsotne |
| surface | virsma |
| plane | plakne |
| constraint (sketch) | ierobežojums |
| dimension | izmērs |
| extrude | izvilkt |
| revolve | apgriezt ap asi |
| fillet | noapaļot |
| chamfer | nofāzēt |
| shell | čaula |
| draft | slīpums |
| drawing | rasējums |
| view (drawing) | skats |
| sheet metal | lokšņu metāls |
| flat pattern | izklājums |
| annotation | anotācija |
| mesh | tīkls |
| assembly | montāža |
| joint | savienojums |
| toolpath | instrumenta trajektorija |
| stock (machining) | sagatave |
| turning (lathe) | virpošana; Turn Facing, Turn Roughing, Turn Finishing: gala virpošana, rupjā virpošana, tīrā virpošana; Grooving: rievu virpošana; Parting Off: nogriešana; Threading: vītņu virpošana (never *pagriezt*, rotating; mitcad#4876) |
| shot (Render workspace) | kadrs; Pick Up: Paņemt izskatu (never *šāviens*, a gunshot; mitcad#4876) |
| orientation cube | orientācijas kubs; its faces, in capitals: PRIEKŠA, AIZMUGURE, KREISĀ, LABĀ, AUGŠA, APAKŠA (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| construction (geometry) | palīgģeometrija (mitcad#5062) |
| contact set | kontaktu kopa (never *kontaktpersonas*, contact persons; mitcad#5062) |
| rest machining; router (CNC) | atlikuma apstrāde (never *atpūta*, leisure); frēzēšana: Router Edge: Malas frēzēšana (never *maršrutētājs*, a network router; mitcad#5062) |
| order (sequence) | secība: Bend Order: Lieces secība (never *pasūtījums*, a purchase order; mitcad#5062) |
| plane (geometry); chamfer | plakne (never *lidmašīna*, an aircraft); nofāze (slīpums is draft; mitcad#5062) |
| blend (curve, surface); fair (a surface) | pāreja: Pārejas līkne; izlīdzināt: Izlīdzināt virsmu (never *godīgs*, honest; mitcad#5062) |
| tool crib (CAM) | instrumentu krātuve (krātuve after the first mention): Tool Cribs: Instrumentu krātuves; Add to Crib: Pievienot krātuvei; Remove from Crib: Noņemt no krātuves; Update from Crib…: Atjaunināt no krātuves…; Update Tools from Crib…: Atjaunināt instrumentus no krātuves…; Build from Cribs…: Izveidot no krātuvēm…; Crib only: Tikai krātuvē; In the crib: Krātuvē (never *gultiņa*/*šūpulis*, a baby's cot or cradle, never *grozs*, a shopping basket; mitcad#5146) |
| router (CNC); router bit | virsfrēze, CNC virsfrēze (the machine; never *maršrutētājs*, a network router); router bit: frēze (the tool type Router bit: Virsfrēzes frēze; never *bit* or *uzgalis*); router bit profiles: Roundover Noapaļojums, Cove Ieliekums, Ogee S profils, Bead Valnītis, Chamfer Fāze, Straight Taisni, Dovetail Bezdelīgaste; Router Edge stays Malas frēzēšana (mitcad#5146) |
| tool (CAM cutter) | instruments (rīks is a software tool; Tools tab: Rīki; mitcad#5146) |
| board feet (Build cut lists) | board feet, kept as the unit name (Latvian has no established name; never *dēļa pēdas*): Board Feet: Board feet; Volume (board feet): Tilpums (board feet) (mitcad#5146) |
| Flare V, Flare Bevel (weld types) | Noapaļotu malu V saduršuve, Noapaļotu malu slīpa saduršuve, in the pattern of V saduršuve and Slīpa saduršuve (pus-V) (never *izliekta šuve*, a convex weld; mitcad#5146) |
| groove weld; stake weld | saduršuve; caurmetinājums (in running text; mitcad#5146) |
| Flex (the tool and what it lays) | Flex (the name is kept; mitcad#5146) |
| body; face | ķermenis (never *korpuss*, *struktūra* or *virsbūve*, a car body); skaldne (never *seja*, a human face, nor *virsma*, which is surface; mitcad#5146) |
| mesh | tīkls: mesh body: tīkla ķermenis (never *acs*, an eye or a stitch, nor *režģis*, a grid; mitcad#5146) |
| origin | sākumpunkts (never *izcelsme*, ancestry; mitcad#5146) |
| construction plane, axis, point | palīgplakne, palīgass, palīgpunkts (never *būvniecības*, building construction; mitcad#5146) |
| slot (sketch) | rieva (never *slots*; mitcad#5146) |
| relief (sheet metal) | atvieglojums (never *reljefs*, a sculpted relief; mitcad#5146) |
| section (sweep, loft) | šķērsgriezums (never *sekcija*; mitcad#5146) |
| path (sweep, curve) | trajektorija (mitcad#5146) |
| Fine, Coarse (a hole's fit; Stock Detail) | Smalks, Rupja (never *Labi*, "good"; mitcad#5195) |
| Edit Tool; Finish Block; Isolate, Unisolate | Rediģēt instrumentu (never *Rediģēšanas rīks*, an editing tool); Pabeigt bloku (never *Apdares bloks*, a finish block); Izolēt, Atcelt izolēšanu (never the states *Izolāts*, *Neizolēts*; mitcad#5151) |
| setup (CAM) | iestatījums: New Setup: Jauns iestatījums; the setup's machine: iestatījuma mašīna (never *iestatīšana*, *uzstādīšana*, the act of setting up; the Setup tab, context RibbonName, is left as it is; mitcad#5151) |
| setup (CAM) in the model's messages; Setup Sheet | iestatījums in both catalogues, the Stock Material messages too; it is masculine, so the words that agree with it change with it (šis iestatījums; Virpas iestatījums tiek ģenerēts vesels); Setup Sheet: Iestatījuma lapa; a setup that is no CAM setup (a configuration being set up, an assistant's setup folder) may keep *uzstādīšana* (mitcad#5364) |
| stake weld; plug weld; Passing (+) | Caurmetinājums (never *Fiksēšana*); Cauruma vai rievas šuve (never *spraudnis*, an electrical plug); Izvirzījums (+) (never *Nodošana*, a handing over); router bit profile Bead: Valnītis in every context (never *Lodīte*; mitcad#5151); the sheet-metal Bead: Stingrības riba, also in its hints (never *Lodīte*, a little ball; a face there is skaldne, never *seja*) |
| Facing (constraint orientation); Library tool gone | Vērstas viena pret otru (never *Plānēšana*); Instrumenta vairs nav bibliotēkā (mitcad#5151) |
| body (model messages too) | ķermenis also in the model's catalogue (never *virsbūve*; mitcad#5151) |
| Stock Detail (Simulate's Display menu) | Display: Attēlojums (never *Displejs*, a screen); Stock Detail: Sagataves detalizācija (Coarse, Normal, Fine: Rupja, Normāla, Smalka, all feminine with detalizācija); the advice names the menu as Attēlojums ▸ Sagataves detalizācija ▸ Smalka (never *noliktava*, a warehouse; mitcad#5198) |
| stock (cut list); the stock in CAM texts | sagatave in every CAM and cut-list text (sagataves, sagatavei, sagatavi, sagatavē; plural sagataves, sagatavju); stock sheet: sagataves loksne; stock length: sagataves garums; stock bar: sagataves stienis; stock body: sagataves ķermenis; stock top, bottom: sagataves augša, apakša; Stock Contours: Sagataves kontūras; Stock to Leave: Atstājamā pielaide; a supplier's stock may keep a supply word (never *noliktava*, a warehouse, *krājums*, a supply, or *akcijas*, shares; mitcad#5354) |

### Maltese (mt)

Use standard Maltese spelling, including ċ, ġ, għ, ħ and ż, and
sentence case. Use the singular imperative for instructions
(*Agħżel xifer*). The pinned Qt selects four forms. The singular
is for 1, the few form for 0 and endings 01–10, the many form for
endings 11–19, and the other form for the remaining counts. A label
such as *Numru ta’ truf: %n* works for a count that may need different
noun forms.

The pinned Qt has no Maltese QtBase catalogue. The file
`qt_dialogs_mt.ts` supplies file-dialog labels and standard buttons
under Qt's own contexts. The build uses a Qt-provided catalogue if
one is available.

| English | Maltese (mt) |
|---|---|
| design | disinn |
| Normal (a hole's fit, between Fine and Coarse) | Medju, beside Irqiq and Oħxon (never *Normali*, the label of the Normal direction; mitcad#5197) |
| project | proġett |
| component | komponent |
| occurrence | istanza |
| body | korp |
| feature | karatteristika |
| sketch | skeċċ |
| face | faċċata |
| edge | xifer |
| vertex | vertiċi |
| curve | kurva |
| surface | wiċċ |
| plane | pjan |
| axis | assi |
| constraint | restrizzjoni |
| dimension | dimensjoni |
| extrude | estrudi |
| fillet | arrotonda x-xifer |
| chamfer | ċamfrina x-xifer |
| drawing | tpinġija |
| annotation | annotazzjoni |
| assembly | assemblaġġ |
| turning (lathe) | tornitura; Turn Facing, Turn Roughing, Turn Finishing: tornitura tal-faċċata, tornitura grezza, tornitura tal-irfinar (never *dawwar*, rotating; mitcad#4876) |
| shot (Render workspace) | xena, plural xeni (never *sparatura* or *injezzjoni*; mitcad#4876) |
| orientation cube | kubu tal-orjentazzjoni; its faces, in capitals: QUDDIEM, WARA, XELLUG, LEMIN, FUQ, ISFEL (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| Fine, Coarse (a hole's fit; Stock Detail) | Irqiq, Oħxon (never *Tmiem*, "end"; mitcad#5195) |
| Stock Detail (Simulate's Display menu) | Dettall tal-istokk (Coarse, Normal, Fine: Oħxon, Normali, Irqiq); the advice names the menu as Wiri ▸ Dettall tal-istokk ▸ Irqiq (mitcad#5198) |

### Lithuanian (lt)

Use sentence case, Lithuanian diacritics and the polite plural imperative
in instructions ("Pasirinkite briauną"). Use short infinitives for actions.
Qt's singular form applies to integers ending in 1, except 11. Use the
nominative plural for counts ending in 2–9 outside 11–19, and the genitive
plural for the remaining counts, including zero and multiples of ten.

Qt 6.12 ships a legacy `qt_lt.qm` with file dialog strings but without
the current standard button keys. When there is no `qtbase_lt.qm`, MitCad
combines that legacy catalogue with `qt_dialogs_lt.ts`. If neither Qt
catalogue is installed, the supplement supplies the standard dialog keys.

| English | Lithuanian (lt) |
|---|---|
| design | modelis |
| Normal (a hole's fit, between Fine and Coarse) | Normalus, beside Tikslus and Šiurkštus (never *Normalė*, the normal vector; mitcad#5197) |
| project | projektas |
| component | komponentas |
| occurrence | egzempliorius |
| body | kūnas |
| solid body | tūrinis kūnas |
| feature | modeliavimo operacija |
| sketch | eskizas |
| file | failas |
| face | siena (solid boundary), paviršiaus dalis (surface patch) |
| edge | briauna |
| vertex | viršūnė |
| surface | paviršius |
| plane | plokštuma |
| constraint (sketch) | apribojimas |
| dimension | matmuo |
| extrude | išstumti |
| revolve | sukti apie ašį |
| fillet | užapvalinti |
| chamfer | nusklembti |
| shell | apvalkalas |
| draft | nuolydis |
| drawing | brėžinys |
| view (drawing) | vaizdas |
| sheet metal | lakštinis metalas |
| flat pattern | išklotinė |
| annotation | anotacija |
| mesh | tinklelis |
| assembly | sąranka |
| joint | jungtis; joint origin: jungties atskaitos taškas |
| rib, bead (sheet metal) | standumo briauna, standumo įspaudas (never the same name, mitcad#4842) |
| toolpath | įrankio trajektorija |
| stock (machining) | ruošinys |
| turning (lathe) | tekinimas; Turn Facing, Turn Roughing, Turn Finishing: galo tekinimas, grubusis tekinimas, baigiamasis tekinimas; Grooving: griovelių tekinimas; Parting Off: nupjovimas; Threading: sriegių tekinimas (never *sukti*, rotating; mitcad#4876) |
| shot (Render workspace) | kadras; Look Through: Žiūrėti per kadrą; Render All Shots: Atvaizduoti visus kadrus, its toolbar label Render All: Visi kadrai (*Atvaizduoti viską* is wider than the room under an icon, and *Atvaizduoti* alone reads as the Render button, Atvaizdavimas; mitcad#5119) (never *šūvis*, a gunshot; mitcad#4876) |
| web (a solid's, a cell grid's) | sienelė (never *žiniatinklis*, the World Wide Web; mitcad#4876) |
| orientation cube | orientacijos kubas; its faces, in capitals: PRIEKIS, GALAS, KAIRĖ, DEŠINĖ, VIRŠUS, APAČIA (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| construction (geometry) | pagalbinė geometrija (mitcad#5062) |
| split; explode (text, block) | skaidyti: Split Body: Skaidyti kūną; Explode Text: Skaidyti tekstą (never *eksploatuoti*, to exploit; mitcad#5062) |
| order (sequence) | tvarka: Bend Order: Lenkimų tvarka (never *užsakymas*, a purchase order; mitcad#5062) |
| router (CNC), router bit | the machine: CNC frezeris (Router in the machine type list: Frezeris; a mill stays frezavimo staklės); router bit: freza (never *antgalis*, *bitas*); Router Edge: Krašto frezavimas, its bit: Krašto frezavimo freza; router bit profiles: Užapvalinimas, Įgaubtas profilis, S formos profilis, Pusapvalis, Nuožula, Tiesus, Kregždės uodega (never *maršrutizatorius*; mitcad#5146) |
| fair (a surface); blend (curve) | išlyginti: Išlyginti paviršių (never *sąžiningas*, honest); perėjimas: Perėjimo kreivė (mitcad#5062) |
| plane (geometry) | plokštuma (never *lėktuvas*, an aircraft; mitcad#5062) |
| tool crib (CAM) | įrankių sandėlis: Tool Cribs: Įrankių sandėliai; Add to Crib: Įdėti į įrankių sandėlį; Update from Crib: Atnaujinti iš įrankių sandėlio; Update Tools from Crib: Atnaujinti įrankius iš sandėlio (short *sandėlis* only where *įrankių* is already in the phrase) (never *lopšys*, *lopšelis*, *lovelė*, a cradle or crib bed, nor *lentyna*, *rinkinys*; mitcad#5146) |
| board feet | board feet, kept as the unit name: Board Feet: Board feet; Volume (board feet): Tūris (board feet) (Lithuanian has no established name for the unit; never *lentų pėdos*; mitcad#5146) |
| Flare Bevel, Flare V (weld types) | Lenktinė nuožulni sandūra, Lenktinė V sandūra, in the pattern of V sandūra, Nuožulni sandūra (pusė V) (mitcad#5146) |
| Flex (the tool and what it lays) | Flex, kept as the command name (never *Lankstus*, an adjective); the item: lankstusis elementas; wire: laidas; cable: kabelis; hose: žarna; strip: juosta (mitcad#5146) |
| setup (CAM) | nustatymas: New Setup: Naujas nustatymas (not *sąranka*, which is the assembly; mitcad#5146) |
| machine (CAM) | staklės (plural noun: *pasirinkite stakles*, *staklių*) (never *mašina*; mitcad#5146) |
| Fine, Coarse (a hole's fit; Stock Detail) | Tikslus, Šiurkštus (never *Gerai*, "good"; mitcad#5195) |
| Edit Tool; Finish Block, Cancel Block; Unisolate | Redaguoti įrankį (never *Redagavimo įrankis*, an editing tool); Baigti bloką, Atšaukti bloką; Atšaukti izoliavimą (never *Neizoliuoti*; mitcad#5151) |
| cutters (CAM) | freza: Flat, Ball, Bull nose end mill: Plokščiagalė, Sferinė galinė, Galinė freza su spinduliu; Chamfer mill: Nusklembimo freza (never *staklės*, a machine); Tapered, Face, Slot, Dovetail, Lollipop, Thread mill: Kūginė, Plokštuminė, Griovelių, Kregždės uodegos, Rutulinė įpjovų, Sriegių freza (never *malūnas*, a flour mill); Tap: Sriegiklis (never *Rasti*, find); Reamer: Plėstuvas (mitcad#5151) |
| stake weld; plug weld | Perlydomoji siūlė (never *Kniedijimas*, riveting); Skylinė arba plyšinė siūlė (never *kištukas*, an electrical plug; mitcad#5151) |
| design (both catalogues) | modelis everywhere: This design: Šis modelis (never *dizainas*; mitcad#5151) |
| Stock Detail (Simulate's Display menu) | Ruošinio detalumas (Coarse, Normal, Fine: Šiurkštus, Normalus, Tikslus); the advice names the menu as Rodymas ▸ Ruošinio detalumas ▸ Tikslus (never *sandėlis*, a warehouse; mitcad#5198) |
| stock (cut list); the stock in CAM texts | ruošinys in every CAM and cut-list text (ruošinio, ruošiniui, ruošinį, ruošiniu, ruošinyje; plural ruošiniai, ruošinių); stock sheet: ruošinio lakštas; stock length: ruošinio ilgis; stock bar: ruošinio strypas; stock body: ruošinio kūnas; stock top, bottom: ruošinio viršus, apačia; Stock Contours: Ruošinio kontūrai; Stock to Leave: Paliekama užlaida (see its row); a supplier's stock may keep a supply word (never *sandėlis*, a warehouse, *atsargos*, a supply, or *akcijos*, shares; mitcad#5354) |
| grain (wood, a panel, a sheet) | pluoštas: Grain Direction: Pluoštų kryptis; Along the grain: Išilgai pluošto; Offcut grain: Atraižos pluoštas (never *grūdai*, cereal grains; W-973) |
| Stock to Leave (an operation's field) | Paliekama užlaida, feminine as *užlaida* is: Radial (wall), Axial (floor) Stock to Leave: Radialinė (sienelės), Ašinė (dugno) paliekama užlaida; Stock to Leave along Z: Paliekama užlaida išilgai Z; a text quotes the label as it reads (genitive Paliekamos užlaidos), and the words that agree with it are feminine (ji, lygi, didesnė) (never *Paliekamas užlaidas*; mitcad#5364) |

### Swedish (sv)

Use standard Swedish with sentence case and short commands in the imperative
("Välj en kant"). Use the Swedish CAD terms below consistently in tool names
and help. Qt uses the singular form for one and the plural form for zero
and the other counts.

| English | Swedish (sv) |
|---|---|
| design | konstruktion |
| Normal (a hole's fit, between Fine and Coarse) | Medel, beside Fint and Grov (never *Normal*, the label of the Normal direction; mitcad#5197) |
| project | projekt |
| component | komponent |
| occurrence | instans |
| body | kropp |
| feature | funktion |
| sketch | skiss |
| face | yta |
| surface | yta |
| edge | kant |
| vertex | hörnpunkt |
| profile | profil |
| plane | plan |
| axis | axel |
| constraint | begränsning |
| dimension | mått |
| parameter | parameter |
| extrude | extrudera |
| revolve | rotera |
| sweep | svep |
| loft | loft |
| fillet | avrunda |
| chamfer | fasa av |
| shell | urholka |
| drawing | ritning |
| annotation | annotering |
| sheet metal | plåt |
| flat pattern | utbredning |
| assembly | sammanställning |
| joint (assembly) | led |
| preferences | inställningar |
| command search | sök kommandon |
| bill of materials | stycklista |
| toolpath | verktygsbana |
| turning (lathe) | svarvning; Turn Facing, Turn Roughing, Turn Finishing: plansvarvning, grovsvarvning, finsvarvning; Grooving: spårstickning; Parting Off: avstickning; Threading: gängsvarvning (mitcad#4876) |
| shot (Render workspace) | kameravinkel; Pick Up: Hämta utseende (never *skott*, a gunshot; mitcad#4876) |
| orientation cube | orienteringskub; its faces, in capitals: FRAM, BAK, VÄNSTER, HÖGER, ÖVER, UNDER (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| construction (geometry) | hjälpgeometri: construction plane, axis, point, curve/line: hjälpplan, hjälpaxel, hjälppunkt, hjälpkurva/hjälplinje; Construction (the View toggle, the sketch type, the Browser folder): Hjälpgeometri, the same text in every context; Construction Set: hjälpgeometrigrupp; construction feature: hjälpgeometrifunktion; construction mode: hjälpgeometriläge. *konstruktion* is the design only; "sheet construction" (how MitCad builds a sheet) is *plåtuppbyggnad* (never *bygg- och anläggningsarbete*, building works; never *byggsats*, *byggplan*, *byggnadsyxor*; mitcad#5062, mitcad#5146) |
| plane (geometry); rail | plan (never *flygplan*, an aircraft); skena (never *järnväg*; mitcad#5062) |
| bend (sheet metal); relief; hem | bockning: Bend Order: Bockordning, Bend Table: Bocktabell; urtag; fals (mitcad#5062) |
| blend (curve, surface); fair (a surface) | övergång: Övergångskurva; jämna ut: Jämna ut yta (mitcad#5062) |
| rest machining; router (CNC); stock (machining) | restbearbetning; fräsning: Router Edge: Fräst kant; ämne, Stock to Leave: Arbetsmån (mitcad#5062) |
| hatching; datum (drawing) | skraffering; referens: Datum Label: Referensetikett (mitcad#5062) |
| Solid, Surface (the tabs) | Solider, Ytor: plural nouns like the other tabs (not the English *Solid*; the RibbonName context; mitcad#5122) |
| tool crib (CAM) | verktygsförråd: Tool Cribs: Verktygsförråd, the crib: verktygsförrådet, Add to Crib: Lägg till i verktygsförrådet, Update from Crib: Uppdatera från verktygsförråd (never *vagga*, *spjälsäng*, *varukorg*, *verktygsvagn*, *verktygslåda*; not *verktygsmagasin*, the machine's tool changer; mitcad#5146) |
| router (CNC); router bit; router bit profiles | CNC-fräs (the machine; *fräsen* where it sits on a face); fräsverktyg (Bit: Fräs); profiles: Kantrundning, Hålkäl, Karnis, Pärlstav, Fasa av, Rak, Laxstjärt (never *router*, a network router, never *bit* or *borr*; extends the row "rest machining; router (CNC); stock (machining)"; mitcad#5146) |
| board feet (Build cut lists) | board feet, kept as the unit name: Board Feet: Board feet, Volume (board feet): Volym (board feet) (Swedish has no established name for the unit; not *brädfot*; mitcad#5146) |
| Flare V, Flare Bevel (weld types) | Rundad V-fog, Rundad fasad fog: in the pattern of V-fog and Fasad fog (halv V) (no English *Flare*; mitcad#5146) |
| setup (CAM) | uppspänning: a CNC setup: en CNC-uppspänning (never *inställning* or *setup*; mitcad#5146) |
| Flex | Flex (the tool name is kept; mitcad#5146) |
| Edit Tool; New Setup; Slicer | Redigera verktyg (never *Redigeringsverktyg*, an editing tool); Ny uppspänning, its toolbar label Uppspänning (never *Ny inställning*); Slicerprogram (never *Skivare*, a slicing machine; mitcad#5151) |
| point (geometry); Facing (constraint orientation) | punkt, punkter, punkten, punkterna (never *poäng*, a score); Mot varandra (never *Planfräsning*, face milling; mitcad#5151) |
| Stock Detail (Simulate's Display menu) | Ämnets detaljnivå (Coarse, Normal, Fine: Grov, Normal, Fin); the advice names the menu as Visa ▸ Ämnets detaljnivå ▸ Fin (never *lager*, a warehouse or inventory; mitcad#5198) |
| stock (cut list); the stock in CAM texts | ämne in every CAM and cut-list text (ämnet, ämnets, ämnen); stock sheet: skivämne; stock length: ämneslängd; stock piece: ämnesbit; stock bar: ämnesstång; stock body: ämneskropp; Stock Material: Ämnesmaterial; Stock Contours: Ämneskonturer; stock top, bottom: ämnets ovansida, undersida; Leftover Stock: Bearbetningsmån; a supplier's stock stays *i lager*; the turning advice names Plunge Free as Dyk: Fri (never *lager*, a warehouse or inventory, *förråd*, *bestånd*, *aktie*, a share, or *stock*, a log; *förråd* is the repository, one word in a text; mitcad#5354) |

### Slovak (sk)

Use sentence case, Slovak diacritics and the polite plural imperative
in instructions ("Vyberte hranu"). Use short infinitives for actions.
Qt uses three numerus forms. Singular is used for 1, the nominative
plural for 2–4 and the genitive plural for all other counts.

Qt's `qtbase_sk.qm` has no macOS application menu texts; the build merges
`qt_dialogs_sk.ts` into it.

| English | Slovak (sk) |
|---|---|
| design | model |
| Normal (a hole's fit, between Fine and Coarse) | Normálne, beside Jemné and Hrubé, as in the Stock Detail menu (never *Normála*, the normal vector; mitcad#5197) |
| project | projekt |
| component | komponent |
| occurrence | výskyt |
| body | teleso |
| solid body | objemové teleso |
| feature | prvok |
| sketch | skica |
| file | súbor |
| face | stena (solid boundary), plocha (surface patch) |
| edge | hrana |
| vertex | vrchol |
| surface | plocha |
| plane | rovina |
| constraint (sketch) | väzba |
| dimension | kóta |
| extrude | vysunúť |
| revolve | rotovať okolo osi |
| fillet | zaobliť |
| chamfer | skosiť |
| shell | škrupina |
| draft | úkos |
| drawing | výkres |
| view (drawing) | pohľad |
| sheet metal | plech |
| flat pattern | rozvin |
| annotation | poznámka |
| mesh | sieť |
| assembly | zostava |
| joint | spoj; Joint Origin: Počiatok spoja; Drive Joint: Pohon spoja (never *Hnací spoj*, a motion link's driver; mitcad#7591) |
| toolpath | dráha nástroja |
| stock (machining) | polotovar, declined: dno polotovaru, horná strana polotovaru, mimo polotovaru, otvor v polotovare, bez polotovaru, nad polotovarom; Stock Detail: Detail polotovaru (Coarse, Normal, Fine: Hrubé, Normálne, Jemné); a stock sheet: doska polotovaru; a stock bar: tyčový polotovar; Stock to Leave and the leftover stock: prídavok na obrábanie (never *zásobník*, a magazine or container, *zásoba*, a supply, or *sklad*, a warehouse, which stays for the tool crib and a supplier's stock; mitcad#5187) |
| mill (CNC) | the machine: frézka (On a mill: Na frézke); the cutter: fréza: Tapered mill: Kužeľová fréza, Slot mill: Drážková fréza, Dovetail mill: Fréza na rybinu, Lollipop mill: Guľová podrezávacia fréza, Thread mill: Závitová fréza (never *mlyn* or *mlynček*, a grain mill or a kitchen mincer; mitcad#5187) |
| shot (Render workspace) | záber; Pick Up: Prevziať vzhľad (never *výstrel*, a gunshot; mitcad#4876) |
| orientation cube | orientačná kocka; its faces, in capitals: PREDNÁ, ZADNÁ, ĽAVÁ, PRAVÁ, HORNÁ, DOLNÁ (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| form (freeform body) | tvar: Edit Form: Upraviť tvar (never *formulár*, a web form; mitcad#5062) |
| home (view) | domovský pohľad: Reset Home: Obnoviť domovský pohľad (never a web home page; mitcad#5062) |
| router (CNC); router bit; Router Edge | the machine: portálová frézka (Router: Portálová frézka; a router the Router Edge sits on: frézka); the cutter: fréza (Router bit: Fréza, never *bit*, *frézovací bit*, *horná fréza*); Router Edge: Frézovaná hrana; router bit profiles as in the catalogue: Zaoblenie hrany, Žliabok, Esovitý profil, Oblý výstupok, Skosenie, Rovno, Rybina (never *smerovač*, a network router); sústruženie: Turn Facing: Čelné sústruženie (mitcad#5062, mitcad#5146) |
| fade (bodies) | stlmiť: Fade Bodies: Stlmiť telesá (mitcad#5062) |
| plane (geometry); relief; hem | rovina (never *lietadlo*); odľahčenie; lem (mitcad#5062) |
| nest (parts) | rozložiť: Nest Parts: Rozložiť diely (never *hniezdo*, a bird's nest; mitcad#5062) |
| tool crib (CAM) | sklad nástrojov (short: sklad): Tool Cribs: Sklady nástrojov; Add to Crib: Pridať do skladu nástrojov; Update from Crib…: Aktualizovať zo skladu nástrojov…; Crib only: Len v sklade (never *kolíska*, *detská postieľka*, *súprava* or *obľúbené*; mitcad#5146) |
| board feet (Build) | board feet, kept as the unit name (Slovak has no established name for this timber unit): Board Feet: Board feet; Volume (board feet): Objem (board feet) (never *doskové stopy*; mitcad#5146) |
| Flare V, Flare Bevel (weld types) | V-zvar zaoblených plôch; 1/2 V-zvar zaoblenej plochy, in the pattern of V Butt: V-zvar, Bevel Butt (Half V): 1/2 V-zvar (never *lievikový*, a funnel; mitcad#5146) |
| Flex | Flex, kept as the tool's name: Some Flex types of the library…: Niektoré typy Flex z knižnice… (mitcad#5146) |
| Fine, Coarse (a hole's fit, the opposite of Coarse; Stock Detail) | Jemné, Hrubé, without a full stop (never *Dobre*, "good" or "OK"; mitcad#5195) |
| Edit Tool; Cancel Block; Unisolate | Upraviť nástroj (never *Nástroj na úpravy*, an editing tool); Zrušiť úpravy bloku (never *Zrušiť blokovanie*); Zrušiť izoláciu (never *Neizolované*, a state; mitcad#5151) |
| cutters (CAM) | the mills as under *mill (CNC)* above (never *mlyn*, *mlynček*, a mill for grain or meat); Counterbore (the cutter): Valcový záhlbník (never *Vŕtanie proti smeru hodinových ručičiek*, counter-clockwise drilling); Bull nose end mill: Koncová fréza s rádiusom; Tap: Závitník (never *Nájsť*, find); Spot drill: Navrtávací vrták; Boring bar: Vyvrtávacia tyč (mitcad#5151) |
| design, sketch, face, draft (both catalogues) | model, skica, stena (plocha for a surface patch), úkos in every text (never *dizajn* or *návrh* for the design, *náčrt*, *tvár*, a human face, nor *návrh* or *nákres* for a draft; a Community draft stays *návrh*; mitcad#5151) |
| Retarget; Open (a to-do's filter) | Zmeniť cieľ; Otvorené (never *Otvoriť*, the command; W-772) |
| Supplier Articles; Machines and Tools | Položky dodávateľov (never *Články*, writings); Stroje a nástroje, the window as the command (W-772) |
| Step Down; Stepover (an operation's fields) | Krok do hĺbky (never *Krok dole*, a step below); Bočný krok; a text quotes the field as it reads (W-965) |
| grain (wood, a panel, a sheet) | vlákna: Grain Direction: Smer vlákien; Along the grain: Pozdĺž vlákien (never *zrno*, a granule; W-970) |
| title block | popisové pole (never *blok nadpisu*; W-970) |

### Slovenian (sl)

Use sentence case and address the user with the polite plural
imperative (*Izberite rob*). Use *ploskev* for a topological face
and *površina* for a surface. Qt uses four numerus forms based on
the last two digits: 01, 02, 03–04 and all other endings.

Qt 6.12 ships a legacy `qt_sl.qm` without the current platform button
context or all file-dialog mnemonics. The build combines it with
`qt_dialogs_sl.ts` when there is no `qtbase_sl.qm`. Installations without
either Qt catalogue use the supplement for standard dialogs.

| English | Slovenian (sl) |
|---|---|
| design | zasnova |
| Normal (a hole's fit, between Fine and Coarse; Stock Detail) | Normalno, beside Fino and Grobo (never *Normala*, the normal vector; mitcad#5197) |
| project | projekt |
| component | komponenta |
| occurrence | primerek |
| body | telo |
| feature | značilka |
| sketch | skica |
| face | ploskev |
| edge | rob |
| vertex | oglišče |
| curve | krivulja |
| surface | površina |
| plane | ravnina |
| axis | os |
| constraint | omejitev |
| dimension | mera |
| extrude | izvlek |
| fillet | zaokrožitev |
| chamfer | posnetje |
| drawing | risba |
| annotation | oznaka |
| assembly | sestav |
| turning (lathe) | struženje; Turn Facing, Turn Roughing, Turn Finishing: čelno struženje, grobo struženje, fino struženje; Grooving: struženje utorov; Parting Off: odrezovanje; Threading: struženje navojev (mitcad#4876) |
| shot (Render workspace) | posnetek; Pick Up: Poberi videz (never *strel*, a gunshot; mitcad#4876) |
| web (a solid's, a cell grid's) | stojina (never *splet*, the World Wide Web; mitcad#4876) |
| orientation cube | orientacijska kocka; its faces, in capitals: SPREDAJ, ZADAJ, LEVO, DESNO, ZGORAJ, SPODAJ (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| cycle (through items) | kroženje: Cycle Bodies: Kroženje teles (never *kolo*, a bicycle; mitcad#5062) |
| repair; match (a surface) | popraviti: Repair Mesh: Popravi mrežo; ujemati: Match Surface: Ujemi površino (never *primerjati*, compare; mitcad#5062) |
| mesh; flat pattern | mreža; razvitje (mitcad#5062) |
| draft; origin | nagib (never *osnutek*); izhodišče (mitcad#5062) |
| belt; hem | jermen; zapognjen rob (mitcad#5062) |
| Solid, Surface (the tabs) | Telesa, Površine: plural nouns like the other tabs (never *Polno*, full; the RibbonName context; mitcad#5122) |
| tool crib (CAM) | zaloga orodij; the crib: zaloga: Tool Cribs: Zaloge orodij; Add to Crib: Dodaj v zalogo; Update from Crib: Posodobi iz zaloge (never *zbirka*, a collection, nor *posteljica*, a cot; the CAM stock is *surovec*, so *zaloga* stays free for the crib; mitcad#5146) |
| router (CNC); router bit | rezkalnik (CNC-rezkalnik; a mill is *rezkalni stroj*); rezkar; router bit profiles: profili rezkarja (never *usmerjevalnik*, a network router, nor *bit*; mitcad#5146) |
| Router Edge; Router Edge Milling | Rezkani rob (the Solid feature); Rezkanje roba (the CAM operation that mills it), so the two names differ (mitcad#5146) |
| board feet | board feet: Board Feet: Board feet; Volume (board feet): Prostornina (board feet); the unit name stays in English, as Slovenian has no name of its own (never *deskovni čevlji*, board shoes; mitcad#5146) |
| Flare V, Flare Bevel (weld types) | Zaobljeni V-zvar, Zaobljeni poševni zvar, in the pattern of V-zvar and Poševni sočelni zvar (pol V); bead: varek; stake weld: prebodni zvar (mitcad#5146) |
| Flex (wires, cables, hoses, strips) | Gibki vod; plural gibki vodi: Flex types: vrste gibkih vodov (never *Flex* left in English; the assembly state Flexible is a different term: gibko; mitcad#5146) |
| setup; stock (CAM) | priprava: New Setup: Nova priprava; surovec: stock sheets: listi surovca (never *nastavitev* or *zaloga*; mitcad#5146) |
| Fine, Coarse (a hole's fit; Stock Detail) | Fino, Grobo (never *Konec*, "end"; mitcad#5195) |
| Edit Tool; Finish Block; Unisolate | Uredi orodje (never *Orodje za urejanje*, an editing tool); Dokončaj blok (never *Blok za zaključek*); Prekliči izolacijo (never *Neizolirano*, a state; mitcad#5151) |
| Stock Detail (Simulate's Display menu) | Podrobnost surovca (Coarse, Normal, Fine: Grobo, Normalno, Fino); the advice names the menu as Prikaz ▸ Podrobnost surovca ▸ Fino (never *zaloga*; mitcad#5198) |
| stock (cut list); the stock in CAM texts | surovec in every CAM and cut-list text (surovca, surovcu, surovcem; plural surovci, surovcev); stock sheet: list surovca; stock length: dolžina surovca (Stock Lengths: Dolžine surovcev); stock bar: palica surovca; stock body: telo surovca; stock top, bottom: vrh, dno surovca; stock pieces: kosi surovca; Stock Contours: Obrisi surovca; Stock to Leave and the leftover stock: dodatek za obdelavo; a supplier's stock may keep *zaloga* (never *zaloga*, a supply, kept for the tool crib, nor *skladišče*, a warehouse, for the stock; mitcad#5354) |

### Danish (da)

Use standard Danish with sentence case and short commands in the imperative
("Vælg en kant"). Use the Danish CAD terms below consistently in tool names
and help. Qt uses the singular form for one and the plural form for zero
and the other counts.

| English | Danish (da) |
|---|---|
| design | design |
| Normal (a hole's fit, between Fine and Coarse) | Normalt, beside Fint and Groft (never *Normal*, the label of the Normal direction; mitcad#5197) |
| project | projekt |
| component | komponent |
| occurrence | forekomst |
| body | legeme |
| feature | funktion |
| sketch | skitse |
| face | flade |
| surface | overflade |
| edge | kant |
| vertex | hjørnepunkt |
| profile | profil |
| plane | plan |
| axis | akse |
| constraint | begrænsning |
| dimension | mål |
| parameter | parameter |
| extrude | ekstrudér |
| revolve | rotér |
| sweep | før langs bane |
| loft | loft |
| fillet | afrund |
| chamfer | affas |
| shell | udhul |
| drawing | tegning |
| annotation | annotering |
| sheet metal | metalplade |
| flat pattern | udfoldning |
| assembly | samling |
| joint (assembly) | led |
| preferences | indstillinger |
| command search | søg efter kommandoer |
| bill of materials | stykliste |
| toolpath | værktøjsbane |
| shot (Render workspace) | kameravinkel; Pick Up: Hent udseende (never *skud*, a gunshot; mitcad#4876) |
| orientation cube | orienteringskube; its faces, in capitals: FOR, BAG, VENSTRE, HØJRE, TOP, BUND (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| construction (geometry) | konstruktion (never *byggeri og anlæg*, building works; mitcad#5062) |
| drawing book | tegningsbog (mitcad#5062) |
| fade (bodies) | dæmp: Fade Bodies: Dæmp legemer (mitcad#5062) |
| turning (lathe) | drejning; Turn Facing, Turn Finishing: plandrejning, findrejning; Parting Off: afstikning (never *drej mod venstre*; mitcad#5062) |
| finishing; rest machining (CAM) | finish: Raster Finishing: Rasterfinish (never *efterbehandling*, post-processing); restbearbejdning (mitcad#5062) |
| bend (sheet metal); hem | bukning: Bend Order: Bukkerækkefølge; fals (mitcad#5062) |
| plane (geometry); hatching | plan (never *fly*, an aircraft); skravering (mitcad#5062) |
| tool crib (CAM) | værktøjsmagasin; the crib: magasinet; Tool Cribs: Værktøjsmagasiner; Add to Crib: Føj til magasin; Remove from Crib: Fjern fra magasin; Update from Crib…: Opdatér fra magasin…; Build from Cribs…: Byg ud fra magasiner…; Crib only: Kun i magasinet (never *kurv*, a shopping basket, *krybbe*, a manger, *vugge*, *barneseng*, a cradle or cot, nor *værktøjsvogn*, a tool trolley; mitcad#5146) |
| router (CNC); router bit | overfræser, CNC-overfræser (never *router*, a network router); fræserbit: Router bit: Fræserbit (never *routerbit*); Router Edge: Kantfræsning; Router Edge Milling: Kantfræsning med overfræser; router bit profiles: Kantafrunding, Hulkehl, Karnis, Perle, Affas, Lige, Svalehale (mitcad#5146) |
| board feet (Build cut lists) | board feet: Volume (board feet): Volumen (board feet) (no established Danish name for the unit, kept as the unit name; mitcad#5146) |
| Flare V, Flare Bevel (weld types) | Rundet V, Rundet faset (after V, Faset; never English *Flare*); the other weld types: Fillet: Kantsøm, Groove: Fugesøm, Spot: Punktsvejsning, Stake: Gennemsvejsning, Plug or Slot: Prop eller slids, Seam: Søm; weld bead: svejsestreng (mitcad#5146) |
| Flex (wires, cables, hoses, strips) | Flex, the tool's name, kept; Flex types: Flex-typer (mitcad#5146) |
| mesh body; solid (body) | netlegeme (never *maskekrop*, *mesh legeme*); massivt legeme (never *fast stof*, *solidt objekt*; mitcad#5146) |
| sheet (sheet metal); relief; stock sheet | plade (not *ark* for a sheet-metal body); aflastning; emneplade (mitcad#5146) |
| Edit Tool; Library tool gone (a crib's status) | Rediger værktøj (never *Redigeringsværktøj*, an editing tool); Ikke længere i biblioteket (mitcad#5151) |
| gear types; Square (choice); Facing (constraint orientation) | Spur, Helical, Herringbone: Ligefortandet, Skråfortandet, Pilfortandet; Bevel: Keglehjul (never *Faset*); Bevel Pair: Keglehjulspar; Rack: Tandstang; Ring: Ringhjul; Worm: Snekke; Square: Firkantet (never *Kvadrat*); Square to Sheet, Square to Path: Vinkelret på pladen, Vinkelret på banen; Facing: Mod hinanden (never *Planfræsning*, face milling; mitcad#5151) |
| stock (CAM); Stock Detail | emne; Stock Detail: Emnedetalje (Coarse, Normal, Fine: Groft, Normal, Fint); the advice names the menu as Visning ▸ Emnedetalje ▸ Fint (never *lager*, a warehouse or inventory; mitcad#5198) |
| stock (cut list); the stock in CAM texts | emne in every CAM and cut-list text (emnet, emnets, emner); stock sheet: emneplade; stock length: emnelængde; stock piece: emnestykke; stock bar: emnestang; stock body: emnelegeme; Stock Material: Emnemateriale; Stock Contours: Emnekonturer; stock top, bottom: emnets top, bund; the finished part is *delen*, never *emnet*; a supplier's stock stays *på lager*; the turning advice names Plunge Free as Dyk: Fri (never *lager*, a warehouse or inventory, *beholdning*, *bestand* or *stok*; mitcad#5354) |
| setup (CAM) | opspænding in both catalogues (opspændingen, opspændingens, opspændinger, opspændingerne): New Setup: Ny opspænding; Setup Sheet: Opspændingsark; the setup's machine: opspændingens maskine; a component's mount setup and an assistant's setup are no CAM setup and stay *opsætning* (never *opsætning* for a CAM setup; mitcad#5364) |
| body, bodies; Body Transfer | legeme, legemer (never *lig*, *ligene*, a corpse); legemeoverførsel (never *kropsoverførsel*) (W-772) |
| cutters (CAM) | Flat end mill: Flad endefræser; Ball end mill: Kuglefræser; Bull nose end mill: Hjørneradiusfræser; Face mill: Planfræser; Chamfer mill: Affasningsfræser; Tapered mill: Konisk fræser; Slot mill: Notfræser; Dovetail mill: Svalehalefræser; Lollipop mill: Lollipopfræser; Thread mill: Gevindfræser; Engraving cutter: Graveringsfræser (never *mølle*, a grain mill, nor *Ansigtsfræser*; W-772) |
| Retarget; Open (a to-do's filter) | Flyt mål; Åbne (never *Åbn*, the command; W-772) |
| Supplier Articles; Library Manager; feed (CAM) | Leverandørartikler; Biblioteksadministrator (never *Biblioteksleder*, a person); tilspænding (never *tilførsel*, a supply; W-772) |
| Work Offset (a setup's field) | Arbejdsforskydning, in every text (never *nulpunktsforskydning* or *arbejdskoordinatforskydning* beside it); work zero: emnenulpunkt (W-965) |

### Estonian (et)

Use standard Estonian with sentence case and short commands in the singular
imperative ("Vali serv"). Use a short label where the context supplies the
object. Qt uses two numerus forms. The counted noun is nominative for one
and usually partitive singular for zero and the other counts.

The pinned Qt release has no Estonian QtBase catalogue. MitCad builds
`qt_dialogs_et.ts` into `qtbase_et.qm` for standard dialogs and buttons.
A catalogue provided by Qt takes precedence.

| English | Estonian (et) |
|---|---|
| design | mudel |
| Normal (a hole's fit, between Fine and Coarse) | Normaalne, beside Peen and Jäme (never *Normaal*, the normal vector; mitcad#5197) |
| project | projekt |
| component | komponent |
| occurrence | eksemplar |
| body | keha |
| feature | toiming |
| sketch | eskiis |
| face | tahk |
| surface | pind |
| edge | serv |
| vertex | tipp |
| profile | profiil |
| plane | tasand |
| axis | telg |
| constraint | piirang |
| dimension | mõõt |
| parameter | parameeter |
| extrude | ekstrudeeri |
| revolve | pööra |
| sweep | juhi mööda rada |
| loft | loo ristlõigetest |
| fillet | ümarda |
| chamfer | faasi |
| shell | õõnesta |
| drawing | joonis |
| annotation | märgend |
| sheet metal | lehtmetall |
| flat pattern | laotus |
| assembly | koost |
| joint (assembly) | liigend |
| preferences | sätted |
| command search | käsuotsing |
| bill of materials | tükitabel |
| toolpath | tööriistarada |
| turning (lathe) | treimine; Turn Facing, Turn Roughing, Turn Finishing: otsatreimine, jämetreimine, viimistlustreimine; Grooving: soonetreimine; Parting Off: mahalõikamine; Threading: keermetreimine (never *pööra*, rotating; mitcad#4876) |
| web (a solid's, a cell grid's) | seinake (never *veeb*, the World Wide Web; mitcad#4876) |
| shot (Render workspace) | võte; Pick Up: Võta välimus; Look Through: Vaata kaamerast (never *lask* or *kuulipilduja*; mitcad#4876) |
| orientation cube | orientatsioonikuup; its faces, in capitals: EES, TAGA, VASAK, PAREM, ÜLAL, ALL (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| construction (geometry) | abigeomeetria (mitcad#5062) |
| rest machining | jääktöötlus (mitcad#5062) |
| surface sweep | Pind mööda rada (never *puhastamine*, cleaning; mitcad#5062) |
| hole callout; balloon | augu kirjeldus (never *nimekiri*, a list); positsioonitähis (never *õhupall*; mitcad#5062) |
| extend to meet | Laienda kokku (never *koosolek*, a meeting; mitcad#5062) |
| explode; hatching; title block | lahuta, lahutusvaade; viirutus; kirjanurk (mitcad#5062) |
| library | teek: Tool Library: Tööriistateek (never *raamatukogu*, a lending library; mitcad#5062) |
| Solid, Surface (the tabs) | Tahkised, Pinnad: plural nouns like the other tabs (the RibbonName context; mitcad#5122) |
| tool crib (CAM) | tööriistamagasin: Tool Cribs: Tööriistamagasinid; Add to Crib: Lisa magasini; Remove from Crib: Eemalda magasinist; Update from Crib: Uuenda magasinist; Build from Cribs: Koosta magasinidest; the crib: magasin (never *häll*, *võrevoodi*, *beebivoodi*, a cradle or cot; never *tööriistakast*, *riiul* or *tööriistaladu*; mitcad#5146) |
| router (CNC); router bit | portaalfreespink (a mill: freespink); the router a Router Edge sits on: ülafrees; router bit: freesiotsak (bit: otsak); Router Edge: Freesitud serv (never *ruuter*, a network router, never *bitt*, a computing bit; mitcad#5146) |
| board feet | Board feet: kept as the unit's name, Estonia has none (timber is measured in m³); Volume (board feet): Maht (board feet) (never *lauajalad*, table legs; mitcad#5146) |
| Flare V, Flare Bevel (weld types) | Kaarjas V-põkk, Kaarjas kaldpõkk: in the pattern of V-põkk, Kaldpõkk (pool V) (never *Kumer V*, *kumer* is the Convex contour, never *Kalle*; mitcad#5146) |
| Flex (the tool and what it lays) | Flex (mitcad#5146) |
| design (in tooltips too) | mudel, also in tooltips (never *kujundus*, *disainilahendus* or *konstruktsioon*; mitcad#5146) |
| Browser; Timeline | mudelipuu; ajajoon (never *brauser*, *ajaskaala*; mitcad#5146) |
| construction plane, axis, point | abitasand, abitelg, abipunkt (never *konstruktsioonitasand*, *ehitustasand*; mitcad#5146) |
| Fine, Coarse (a hole's fit; Stock Detail) | Peen, Jäme (never *Hea*, "good"; mitcad#5195) |
| Finish Block, Cancel Block, Edit Block; Unisolate | Lõpeta plokk (never *Viimistlusplokk*, a finishing block), Tühista plokk, Muuda plokki; Tühista isoleerimine (never *Isoleerimata*, a state; mitcad#5151) |
| cutters (CAM); bit | frees: Lameotsfrees, Sfäärotsfrees, Raadiusega otsfrees, Faasifrees, Kooniline frees, Laupfrees, Soonefrees, Kalasabafrees, Kerafrees (never *veski*, a flour mill, nor English left); Bit: Otsak (never *Bitt*; mitcad#5151) |
| stake weld; plug weld; Passing (+) | Läbikeevis (never *Needistus*, riveting); Avakeevis või pilukeevis (never *pistik*, an electrical plug); Väljaulatuv (+) (mitcad#5151) |
| Timeline; Record Macro; Glue Flap; member (framing) | Ajajoon; Lindista makro, recording: lindistamine (Save Macro stays Salvesta makro); Liimiklapp (never *Liimiklamber*, a clamp); element (never *liige*, a club member; mitcad#5151) |
| library (both catalogues) | teek in every text: teegi, teeki, teegis, teegist, teegid; Library tool gone: Tööriista pole enam teegis (mitcad#5151) |
| stock (CAM); Stock Detail | toorik; Simulate's Display menu: Kuva (never *Ekraan*, a screen); Stock Detail: Tooriku detailsus (Coarse, Normal, Fine: Jäme, Normaalne, Peen); the advice names the menu as Kuva ▸ Tooriku detailsus ▸ Peen (never *varu*, a reserve, nor *detail*, a machine part; mitcad#5198) |
| stock (cut list); the stock in CAM texts | toorik in every CAM and cut-list text (tooriku, toorikut, toorikusse, toorikus, toorikust, toorikule; plural toorikud, toorikute); stock sheet: toorikuleht; stock length: tooriku pikkus (Stock Lengths: Toorikute pikkused); stock bar: toorikvarras; stock body: tooriku keha; stock top, bottom: tooriku ülapind, põhi; stock pieces: toorikutükid; Stock Contours: Tooriku kontuurid; Stock to Leave: jäetav varu, the leftover stock: töötlusvaru (*varu* only for these allowances and margins; never *ladu*, *laoseis* or *varud*, a warehouse, an inventory or a supply, nor *vars*, a shaft; mitcad#5354) |

### Turkish (tr)

Use standard Turkish and sentence case, with short singular imperatives for
instructions ("Bir kenar seç") and concise noun phrases for field labels.
Keep dotted `İ` and dotless `ı` distinct. Qt uses one numerus form for
Turkish. Keep the counted noun singular after a number, as in `%n yüz`.

Use the CAD terms below consistently. The CAM terms follow the Turkish
Ministry of National Education's
[Computer-Controlled Manufacturing course](https://meslek.meb.gov.tr/upload/dersmateryali/pdf/B%C4%B0LG%C4%B0SAYAR%20KONTROLL%C3%9C%20%C3%9CRET%C4%B0M%2011%20%28CNC-CAM%29%20%28Makine%20ve%20Tasar%C4%B1m%20Tek%29.pdf).

| English | Turkish (tr) |
|---|---|
| design | tasarım |
| Normal (a hole's fit, between Fine and Coarse) | Orta, beside İnce and Kalın (never *Normal*, the label of the Normal direction; mitcad#5197) |
| project | proje |
| component | bileşen |
| occurrence | bileşen örneği, in every count and message: This Occurrence: Bu bileşen örneği; All Occurrences: Tüm bileşen örnekleri; occurrence path: bileşen örneği yolu; the values `occurrence` and `occurrences` stay as typed (never *olay*, an event, which is a filament change's, *oluşum*, *rastlantı*, a coincidence, nor *tekrar*; mitcad#7860) |
| body | gövde: Bodies: Gövdeler; All bodies: Tüm gövdeler; Missing body: Eksik gövde; the stored bodies: depolanan gövdeler (never *ceset*, *vücut* or *beden*, a corpse or a human body, in any of their forms; mitcad#7698, mitcad#8005) |
| solid body | katı gövde |
| feature | unsur |
| sketch | çizim, 3D çizim: Create Sketch: Çizim oluştur; Edit, Finish, Cancel Sketch: Çizimi düzenle, bitir, iptal et; Convert to 3D Sketch: 3D çizime dönüştür; Convert to Unlinked Sketch Geometry: Bağlantısız çizim geometrisine dönüştür; Sketch Dimension: Çizim ölçüsü, its Driven: Sürülen; Sketch Palette: Çizim paleti; Sketch Blocks: Çizim blokları (never *skeç*, a comedy sketch, *eskiz*, *taslak*, a draft, *kroki* nor *Sketch*; mitcad#7858) |
| face | yüz |
| surface | yüzey |
| edge | kenar |
| vertex | köşe noktası |
| profile | profil |
| plane | düzlem: construction plane: yapı düzlemi; origin plane: orijin düzlemi; On Plane: Düzlemde; On Sketch Plane: Çizim düzleminde; Keep Plane: Düzlemi koru; Release Plane: Düzlemi serbest bırak; Release from Plane: Düzlemden serbest bırak; Redefine Sketch Plane: Çizim düzlemini yeniden tanımla (never *uçak*, an aircraft, which is the Aircraft study's, *uçuş*, a flight, nor *plan*; mitcad#7858) |
| axis | eksen |
| constraint | kısıtlama |
| dimension | ölçü, to dimension: ölçülendirmek: Show Dimensions: Ölçüleri göster; Edit Dimension: Ölçüyü düzenle; Add Dimension: Ölçü ekle; Size Dimension: Boyut ölçüsü; dimensional accuracy: ölçü doğruluğu; boyut is a size, and the dimension of a space (3 boyutlu) or of a NURBS curve (never *boyut* for a dimension of a sketch or a drawing; mitcad#7861) |
| bend (sheet metal, a board); its fields | büküm, the verb bük: Bend Line: Büküm çizgisi; Bend Radius: Büküm yarıçapı; Own Bend Radius: Özel büküm yarıçapı; Bend Edges: Büküm kenarları; Bend Order: Büküm sırası; Bend Notes: Büküm notları; Bend Allowance, Deduction: Büküm payı, Büküm kesintisi; Bend Table: Büküm tablosu (Export Bend Table: Büküm tablosunu dışa aktar); Double Bend: Çift büküm; Trim to Bend: Büküme kadar buda; a formed bend: şekillendirilmiş büküm; bending under a load (Simulate) stays eğilme (never *Bend*, *eğri*, a curve, *eğme* nor *İhraç Et* alone; mitcad#7635) |
| relief (a sheet's cut at a bend or a corner) | boşaltma: Bend Relief: Büküm boşaltması; Corner Relief: Köşe boşaltması (its button: Köşe boşalt.); Relief Depth, Width, Shape, Size: Boşaltma derinliği, genişliği, şekli, boyutu; the raised relief of a print: kabartma (never *Relief*, *yardım*, help, *tahliye* nor *rahatlatma*; mitcad#7635) |
| lofted flange | geçişli flanş; its facet: düz yüzey parçası; die formed: kalıpta şekillendirilmiş (never *yükseltilmiş*, raised; mitcad#7635) |
| kerf; Kerf Cuts; Kerf Bend | the width a cut takes away: kesim genişliği (Kerf: Kesim genişliği); the slot cut into a board: yarık, plural yarıklar (Kerf Width: Yarık genişliği; Kerf Angle: Yarık açısı); Kerf Cuts: Yarık Kesimleri (its button: Yarıklar); Kerf Bend: Yarıklarla bükme (its button: Yarıklı Bükme) (never *kerf*; mitcad#7635) |
| tapped (a hole) | kılavuz çekilmiş: Tapped: Kılavuz çekilmiş; a tapped hole: kılavuz çekilmiş delik (never *tıkanmış*, blocked; mitcad#7635) |
| Straight; Staggered; Radius | Düz; Şaşırtmalı; Yarıçap (Tool Radius: Takım yarıçapı; Control Radii: Kontrol yarıçapları), where a fillet is a radyus (never *Doğru*, correct, *Değişken*, variable, nor *Radius*; mitcad#7635) |
| hem; rip; unfold; refold; groove; hub; flip | Kenar kıvrımı; Yırtma; Açma; Yeniden katlama (its button: Yeniden katla); Kanal (turned) and Oluk (a weld's type); Göbek; Ters çevir (never *Ev*, a house, *Çıkar*, remove, nor *Kapat*, close; mitcad#7635) |
| parameter | parametre |
| driven, driving (a dimension, a motion) | sürülen ölçü, süren ölçü: Make Driven: Sürülen yap; Make Driving: Süren yap; Make Driven in %1: %1 içinde sürülen yap; a motion link's Driver, Follower: Süren, İzleyen; a gear's driver, driven gear stay döndüren, döndürülen dişli (never *sürüklenmiş*, dragged, *yönetilen*, managed, *yürütülen*, *sürücü*, a driver, nor *sürüş*, a drive in a car; mitcad#7860) |
| construction (geometry); construction set | yapı geometrisi: Construction: Yapı geometrisi; construction plane, axis, point, curve, line: yapı düzlemi, ekseni, noktası, eğrisi, çizgisi; construction feature, reference: yapı unsuru, referansı; yapı seti: New Construction Set: Yeni yapı seti (never *inşaat*, building work, *inşa*, *yapım*, making, nor *yardımcı*, which is the auxiliary view's; mitcad#7860) |
| projected view; projected geometry; Project | İzdüşüm görünümü; izdüşüm geometrisi; İzdüşüm al (never *tahmin edilen*, guessed; mitcad#7860) |
| parent | with what it is: a view's: üst görünüm: Its Parent's: Üst görünümünki; Twice Its Parent's: Üst görünümünkinin iki katı; In Line with Its Parent: Üst görünümüyle hizalı; a component's: üst bileşen; a group's, a folder's, a category's: üst grup, üst klasör, üst kategori; Select Parent: Üst Öğeyi Seç (never *anne*, *baba* or *ebeveyn*, a mother and father, nor *ana*; mitcad#7860) |
| section (what a cut shows, a profile's, a loft's); section line | kesit: Section Analysis: Kesit analizi; the section view: Kesit görünümü; Local, Half, Angled Section: Yerel, Yarım, Açılı kesit; Offset Section: Kademeli kesit; Mesh Section: Ağ kesiti; Section Size, Position, Thickness: Kesit boyutu, konumu, kalınlığı; kesit çizgisi. A stretch of a wing's span, and a section of a form, a file or the guide, is a bölüm (never *bölüm* for a cut, nor *kesim*, the cutting; mitcad#7860) |
| Fade Bodies; a thread's fade | Gövdeleri soluklaştır (its button: Soluk gövdeler), also in the setting and the texts that name it; diş çıkışı: Fade Ends, Size, Length: Diş çıkışı uçları, boyutu, uzunluğu (never *Boşluklar*, gaps, nor *soyunma*, undressing; mitcad#7860) |
| pulley; belt; shaft | kasnak; kayış: Belt Drive: Kayış tahrik; Check Belt: Kayışı denetle; Belt Width: Kayış genişliği; timing belt: triger kayışı; mil: Shaft Bore: Mil deliği; Shaft Spline: Kamalı mil; the shaft's spline: milin kaması (never *rulman*, a bearing, *kazık*, a pile, *kemer*, a belt to wear, *şaft*, nor *eksen* for the shaft itself; mitcad#7860) |
| extrude | ekstrüzyon |
| revolve | döndürme |
| sweep | süpürme |
| loft | kesitlerden oluştur |
| fillet | radyus |
| chamfer | pah |
| shell | kabuk |
| drawing | teknik resim, in every text and file filter, an imported DXF or DWG drawing too: Create Drawing: Teknik resim oluştur (its button: Resim oluştur); Close Drawing: Teknik resmi kapat; Insert Drawing View: Teknik resim görünümü ekle; Drawing Book: Teknik resim kitabı (its button: Resim kitabı); Edit in Source Drawing: Kaynak teknik resimde düzenle; Shop Drawings: Atölye teknik resimleri; the title block's DRAWING NO.: TEKNİK RESİM NO.; an SVG drawing brought into a sketch: SVG dosyası; the act of drawing: çizim (never *çizim* for the document, which is a sketch, *çizme*, a boot, nor *çekim*, a shot; mitcad#7856) |
| snapshot; turntable | anlık görüntü: Snapshot saved as: Anlık görüntü … olarak kaydedildi; Quick Snapshot, short of room under its icon: Hızlı Görüntü; döner tabla: Turntable speed: Döner tabla hızı (never *fotoğraf*, a photo, *snapshot*, *Turntable*, *döngü tahtası* nor *döner masa*; mitcad#7856) |
| Freeze Projection; Freeze in Place | Projeksiyonu dondur; Yerinde dondur (never *dondurun*, *Dondur Projeksiyonu* nor *Yerinde dur*, stay in place; mitcad#7856) |
| Extend to Meet | Kesişime uzat; its errors say kesişmek for the curves (never *buluşmak için*, to meet up, *toplantı*, a meeting of people; mitcad#7856) |
| taper (an extrusion's, a hole's, a thread's); tapered | koniklik; konik: Taper Angle: Koniklik açısı; Taper Edges: Koniklik kenarları, the field with its edges, Tapered Edges: Konik kenarlar; Taper Type: Koniklik tipi; Taper By: Koniklik tanımı; Tapered: Konik; taper pipe thread: konik boru dişi; a spindle's taper: koni (ISO Taper: ISO konisi); a wing's: sivrilme; grooves that taper out: incelerek bitmek (never *Taper*, *kavisli*, curved, nor *kalınlaşma*, thickening; mitcad#7856) |
| nut; rivet nut; slot nut; nut pocket | somun; perçin somun; kanal somunu; somun cebi (never *çekirdek*, a core or the geometry kernel, *mantar*, a mushroom, *çubuk*, a rod, nor *maya*, yeast; mitcad#7856) |
| Outer, Inner | Dış, İç: Outer, then inner: Önce dış, sonra iç (never *Dışarıda*, outside as a place; mitcad#7856) |
| Count (a field) | Adet, also in a text that quotes the field: By Count: Adede göre; the count of something: … sayısı (Tab Count: Tab sayısı) (never *Sayma* nor *sayım*, the act of counting; mitcad#7856) |
| Fit the Hole, the Shaft to the Thread | Deliği dişe uydur; Mili dişe uydur; done: dişe uydurulan delik, mil (never *tel*, a wire, *şeftali*, a peach, nor *ip*, a rope; mitcad#7856) |
| annotation | açıklama |
| sheet metal | sac metal |
| flat pattern | sac açınımı |
| import | the verb içe aktar, the noun içe aktarma, imported: içe aktarılan (what was imported), içe aktarıldı (it was): Import…: İçe aktar…; Import Machine: Makineyi içe aktar; Import from Library…: Kütüphaneden içe aktar…; Import from Slicer: Dilimleyiciden içe aktar; Import Report: İçe aktarma raporu; Import Tolerance: İçe aktarma toleransı (never *İhraç Et* or *ihracat*, which are export, nor *ithal*, *ithalat*, goods brought into a country; mitcad#7639) |
| allowance (a bend's, a thread's, a skin's) | pay: Allowance per 90°: 90° başına pay; Upper, Lower Allowance: Üst, Alt pay; Skin allowance: Kaplama payı; an assistant's usage allowance: kullanım hakkı (never *yardım*, help, nor *izin*, a permission; mitcad#7639) |
| Aligned (a dimension, a flange's extension) | Hizalı; aligned to: … ile hizalı, hizalandı (never *Doğrulanmış*, verified; mitcad#7639) |
| crease (board); Crease, Uncrease (a Form's edges) | katlama çizgisi: Crease Table: Katlama çizgisi tablosu; Crease Deduction: Katlama çizgisi kesintisi; flute: flüt; blank: açınım; the Form commands: Keskinleştir, Keskinliği kaldır, a creased edge: keskin kenar, its Sharpness: Keskinlik; a break inside a surface: kırık (never *Tablosunu Kapat*, close its table, *Karşılaştırma*, a comparison, nor *kat izi*; mitcad#7639) |
| Vertices; Start Vertex | Köşe noktaları; Başlangıç köşe noktası: a vertex is a köşe noktası in every text and count; köşe alone is a corner, and the vertex of an angle (only the button of Point at Vertex, short of room, reads Köşede nokta) (never *Vertex*, *nokta* alone, nor *köşegen*, a diagonal; mitcad#7639) |
| Diagonal (a corner's shape, a knurl) | Çapraz; the diagonal of a box: köşegen (never *Diyagonal*; mitcad#7639) |
| counterbore, countersink, counterdrill (a hole's) | silindirik havşa, konik havşa, konik tabanlı havşa (its wide cylinder has a conical floor): Counterbore Depth: Silindirik havşa derinliği; Countersink Angle: Konik havşa açısı; a countersunk hole: konik havşalı delik; a countersunk screw head: havşa baş; the cutters: Silindirik havşa matkabı, Havşa matkabı (never *karşı delik*, an opposite hole; mitcad#7639) |
| hem; unfold; refold; punch (sheet metal) | kenar kıvrımı, its forms Düz, Açık, Göz yaşı, Kıvrık, İp, İkili; Açma (its feature: Açma unsuru; unfold equation: açma denklemi), whose variables `thickness`, `radius` and `angle` stay as typed; Yeniden katlama (its button: Yeniden katla); Zımbalama, the tool: zımba, a punched form: zımba formu (never *Ev*, a house, *kenar*, an edge, *Kapat*, close, for either command, *yumruk*, a fist, nor *delik*, a hole, for a punch; mitcad#7616) |
| gear; its kinds; mesh | dişli: spur: düz; helical: helisel; herringbone: balıksırtı; bevel: konik; crown: taç; ring: iç; lantern: fener; cycloidal, hypocycloid: sikloid, hiposikloid; Gear Drive: Dişli tahrik; Gear Train: Dişli dizisi; driver, follower gear: döndüren, döndürülen dişli; planet, sun: gezegen, güneş dişlisi; Bevel Pair: Konik dişli çifti; Crown Drive: Taç dişli düzeni; pinion: pinyon; rack: kremayer; mesh: kavramak, the mesh: kavrama; backlash: diş boşluğu; undercut: alttan oyulma; profile shift: profil kaydırma; helix angle: helis açısı; hand: helis yönü (never *tekerlek*, a vehicle's wheel, *fren*, a brake, *vites*, a car's gear, *ağ*, a net, nor *konveks*; mitcad#7616) |
| worm; worm wheel; starts; lead angle | sonsuz vida; sonsuz vida çarkı (the wheel: çark); Worm Drive: Sonsuz vida düzeni; throated: boğazlı; Starts: Ağız sayısı; adım açısı (never *solucan*, the animal, nor *ön açı*, a front angle; mitcad#7616) |
| bearing; raceway; race | rulman; yuvarlanma yolu; bilezik (iç, dış bilezik); a load's support stays yatak: Bearing Load: Yatak yükü (never *tekerlek*, *yastık*, a pillow, *yarış pisti*, a race track, nor *yarış*, a race that is run; mitcad#7616) |
| lathe | torna; lathe tool: torna takımı; live tool: tahrikli takım; turret: taret; chuck: ayna; turning post: tornalama son işlemcisi; a mill: freze (never *direksiyon*, a steering wheel, *testere*, a saw, *direk*, a post, *değirmen*, a grain mill, nor *tekerlekli sandalye*, a wheelchair; mitcad#7616) |
| Fixed; Rest | Sabit; the sketch's Fix, Unfix: Sabitle, Serbest bırak; to fix what fails: düzelt; a report that is mended: Düzeltildi; the plastic Rest: Dayanak; a joint's or a constraint's: dinlenme konumu, değeri, açısı; Rest From: Kalan malzeme kaynağı (never *Doğrulandı*, verified, *süslü*, fancy, *tamir edildi*, repaired, nor *Dinlen*, have a rest; mitcad#7616) |
| free cell | boş hücre: Fill Free Cells: Boş Hücreleri Doldur; Clear Cells: Hücreleri Sil (never *bedava* or *ücretsiz*, free of charge; mitcad#7616) |
| Router Edge; router bit | Kenar frezeleme (its button: Kenar Freze), the feature: Kenar frezeleme unsuru, the operation: Kenar frezeleme operasyonu; freze ucu (never *yönlendirici*, a network's router; mitcad#7616) |
| Sheet Cut; Convert to Sheet Metal | Sac kesme, in a sentence too: orada Sac kesme gibi; Sac metale dönüştür (never *Sac Kesimi*, a second name for the command, nor *Yazı*, a text; mitcad#7616, mitcad#7854) |
| fit clearance; shaft angle; mesh with; mesh angle | Geçme boşluğu; Mil açısı; Kavradığı dişli; Kavrama yönü (never *Uzunluk*, a length, *ağ*, a net, nor *kavrama açısı*, the pressure angle's other name; mitcad#7622) |
| rolling circle; eccentricity; lobe; hub | yuvarlanma dairesi: Addendum, Dedendum Rolling Circle: Diş başı, Diş tabanı yuvarlanma dairesi; eksantriklik; lob (Lobes, a count: Lob sayısı); göbek (never *ekleme*, adding, *eğrilik*, curvature, *eksensizlik*, having no axis, nor *hub*; mitcad#7622) |
| contact set | temas seti, plural temas setleri (never *kişi*, a person; mitcad#7622) |
| Flip | Ters çevir, with what it turns: X'i ters çevir, Tarafı ters çevir, Yön 2'yi ters çevir; flipped: ters çevrilmiş; a text that quotes the control quotes Ters çevir (never *Flip*, *Çevir*, turn or translate, nor *dönüştür*, convert; mitcad#7622) |
| datum | referans, plural referanslar: Datum Label: Referans etiketi (its button: Referans); Datum Elevation: Referans yüksekliği; origin datum: orijin referansı; datum plane: referans düzlemi; height, length datum: yükseklik, uzunluk referansı; to refer to a datum: bir referansa başvurmak; the API's `"datum"` stays as typed (never *tarih*, a calendar date, *veri*, data, nor *datum*; mitcad#7865) |
| helix; helical | helis; helisel: Helix Curve: Helis eğrisi; Surface Helix: Yüzey helisi; Helix Angle, Radius, Height: Helis açısı, yarıçapı, yüksekliği; Helical Teeth: Helisel dişler; Spur or Helical: Düz veya helisel; Helical Ramp Diameter: Helisel rampa çapı; Helical Bore: Helisel frezeleme (its button: Helisel); helicoid: helikoit; a flat spiral: spiral; the coil has its own word (never *sarmal* nor *Spor*, a sport, for spur; mitcad#7865) |
| ironing (print settings) | ütüleme: Ironing speed, flow, pattern: Ütüleme hızı, akışı, deseni; Ironing inset: Ütüleme iç payı; Support ironing: Destek ütüleme, with its settings: Destek ütüleme yönü, akışı, hızı (never *demirleme*, anchoring a ship, *demircilik*, a smith's trade, nor *dikiş*, a seam; mitcad#7865) |
| extent | uzanım: Extent (how far a feature or a pattern goes): Uzanım; Fit to Extent: Uzanıma sığdır; Body Extent: Gövde uzanımı; Face Extents: Yüz uzanımları; width extent: genişlik uzanımı; has no extent: uzanımı yok; a drawing's extents (its drawn area): kapsam (never *boyut*, a size, *genişlik*, a width, nor *uzantı*, an extension; mitcad#7865) |
| 3D; 2D | 3B; 2B, declined as 3B'ye, 3B'nin: 3D Sketch: 3B çizim; Create, Convert to 3D Sketch: 3B çizim oluştur, 3B çizime dönüştür; 3D view: 3B görünüm; 3D model: 3B model; 3D Print, 3D printing: 3B baskı; 3D mouse: 3B fare; 2D Sketch: 2B çizim; Anaglyph 3D: Anaglyph 3B (never *3D*, *3 boyutlu*, *2D* nor *2 boyutlu*; mitcad#7865) |
| emboss | Kabartma; to emboss: kabartmak (never *Baskı*, a print; mitcad#7622) |
| pattern (of features, components, sketch curves, holes, toolpaths) | çoğaltma, to pattern: çoğaltmak, patterned: çoğaltılan: Rectangular Pattern: Dikdörtgen çoğaltma; Circular Pattern: Dairesel çoğaltma (its button: Dairesel çoğalt); Pattern on Path: Yol boyunca çoğaltma (Yolda çoğalt); Pattern at Points: Noktalarda çoğaltma (Noktada çoğalt); Table Pattern: Tablolu çoğaltma (Tablolu çoğalt); Edit Pattern: Çoğaltmayı düzenle (Çoğalt. düzenle); Follow Pattern: Çoğaltmayı izle; Pattern Type: Çoğaltma türü; Center Pattern: Merkez çoğaltması; toolpath pattern: takım yolu çoğaltması; an instance of it is an örnek, an array a dizilim (never *model*, *motif*, *patern*, *örüntü* nor *örnek*, an example, for the pattern; mitcad#7861) |
| pattern (drawn: a line's, a hatch's, an infill's); a cutting pattern | desen: Line Pattern: Çizgi deseni; Infill Pattern: Dolgu deseni; Support pattern: Destek deseni; the Pattern of Round Finishing (its path): Yol biçimi; the outline a sheet is cut to: açınım (never *örnek* nor *motif*; mitcad#7861) |
| projection; projected; to project (geometry) | izdüşüm; izdüşümünü almak: Projection Link: İzdüşüm bağlantısı (its button: İzdüşüm bağı); Freeze Projection: İzdüşümü dondur; Project Again: Yeniden izdüşüm al; Projected Curve: İzdüşüm eğrisi; Projected Sketch: İzdüşümü alınan çizim; Clean Up (Stale) Projections: İzdüşümleri temizle, Eski izdüşümleri temizle; Update, Repair Assembly Projections: Montaj izdüşümlerini güncelle, onar (never *projeksiyon*, *yansıtma*, which is a mirror's, *projelendirme*, planning a project, nor *proje*, a project; mitcad#7861) |
| thread (a screw's) | diş; vida dişi where a gear's or a cutter's tooth could be meant: Thread Size: Diş boyutu; Cosmetic Thread: Kozmetik diş; threaded: dişli; threaded joint: dişli birleşim; Threading: Diş açma; starts: ağız; a program's thread: iş parçacığı (never *iplik*, yarn, *ip*, a rope, *tel*, a wire, nor *konu*, a topic; mitcad#7861) |
| undercut | a thread's: boşaltma kanalı (the group: Diş boşaltma kanalı): Undercut Size, Width, Diameter, Radius, Angle, Ends: Boşaltma kanalı boyutu, genişliği, çapı, yarıçapı, açısı, uçları; a gear tooth's: alttan oyulma; a turned profile's, a mold's and an edge symbol's: alt kesim (never *alt kesme* nor *aşağı kesme*, cutting downwards; mitcad#7861) |
| coil (the Coil command) | helezon; an electric one: bobin (never *sıvı*, a liquid, *sarkaç*, a pendulum, nor *bobin* for the body; mitcad#7861) |
| rigid | rijit: Rigid Group: Rijit grup; Rigid (a joint's kind): Rijit; Leave It Rigid: Rijit bırak; Rigidity: Rijitlik; rigid motion: rijit hareket (never *katı*, a solid, nor *sert*, hard; mitcad#7861) |
| Corner Chamfer | Köşe Pahı (never *çizgi*, a line, nor *eğri*, a curve; mitcad#7622) |
| kerf; Kerf Cuts; Kerf Bend | kerf, the trade's own word, declined without an apostrophe (kerfin, kerfe, kerfler); Kerf Cuts: Kerf Kesimler; Kerf Bend: Yarıklarla bükme (its button: Yarıklı Bükme) (never *Sistem*, a system; mitcad#7622) |
| face mill; rest machining | alın frezesi; Kalan talaşı işleme (its button: Kalan Talaş), in a sentence kalan talaşı işleme (never *dövme*, a tattoo, *fren*, a brake, *mola*, a break, nor *geri kalan makineleme*; mitcad#7622) |
| assembly | montaj |
| joint (assembly) | bağlantı; Joint Origin: Bağlantı Orijini; Drive Joint: Bağlantıyı hareket ettir (never *sürüş*, driving a car; mitcad#7591) |
| joint (timbers, frame profiles, panels, sheets, welded parts, pipes, threads) | birleşim, apart from the assembly joint: Wood Joint: Ahşap birleşim; Finger Joint: Parmak birleşimi (its button: Parmak birl.); Box, Shelf, Corner Joint: Kutu, Raf, Köşe birleşimi; Joint Depth: Birleşim derinliği; Joint Edges: Birleşim kenarları; Joinery: Ahşap birleşimler (never *birleşme*, *birleştirme*, *eklem* or *ortak*; mitcad#7603). The gear drive's Housing Joint is an assembly joint: Muhafaza bağlantısı |
| kinds of wood and frame joint | Dado: Enine kanal; Rabbet: Basamaklı kanal; Tongue and Groove: Lamba zıvana; Butt: Küt; Miter: Gönye (mitered: gönyeli; Miter Spline, Key: Gönye birleştirme çıtası, Gönye kaması); Dovetail: Kırlangıç kuyruğu (Through, Half-Blind, Sliding: Açık, Yarı gizli, Kızaklı kırlangıç kuyruğu); Half Lap, Cross Lap: Yarım, Çapraz bindirme; Housing: Yuvalı birleşim; Notch: Çentik; Bridle: Çatal geçme; Mortise and Tenon: Zıvanalı birleşim (mortise: zıvana yuvası, tenon: zıvana); Loose Tenon: Yabancı zıvana; Dowel: Kavela; Biscuit: Bisküvi; Pocket Hole: Cep deliği; Scarf: Eğik bindirme; Dogbone: Köpek kemiği; on the bisector: açıortayda (never *Zarlar*, dice, *Kıç*, buttocks, *Kuğukuşu*, a swan, *Kurabiye*, a cookie, *Şalvar*, trousers, *Ayakkabılar*, shoes, *Yarı Tur*, half a round, or *Ev* and *Konut*, a house; mitcad#7609, mitcad#7634, mitcad#7635). The gear drive's Housing is a casing: Muhafaza |
| weld; weld symbol | kaynak; kaynak sembolü; fillet weld: köşe kaynağı; butt and groove weld: alın kaynağı (Weld's type Groove: Oluk; the groove itself: kaynak ağzı); spot, seam, stake weld: nokta, dikiş, nüfuziyet kaynağı; plug or slot weld: dolgu veya yarık kaynağı; back, field weld: arka kaynak, montaj kaynağı; Weld Tolerance: Kaynak toleransı (never *döküm*, a casting, *varil*, a barrel, *sıva*, plaster, or *Tavsiye ederim*, I recommend; mitcad#7609) |
| pitch | hatve: of a thread, a helix, a coil, a tap, a turn of a helical bore and a propeller's blade; adım: the spacing of a gear's, pulley's, rack's or knurl's teeth, of welds, holes and grid points (Spot Pitch: Punta aralığı; Row Pitch: Satır aralığı); pitch diameter, circle, line: bölüm çapı, dairesi, doğrusu; a bevel gear's pitch angle: bölüm konisi açısı; a roof's: eğim (Mono-pitch: Tek eğimli); a view's and an aircraft's: yunuslama (never *Piç*, an insult, *pist*, a runway, *ses*, a sound, nor *açı*, an angle; mitcad#7614) |
| groove | oluk: a modeled thread's, a pulley's, a knurl's and a lip's; kanal: in turning (Grooving: Kanal açma), a retaining ring's, a thread undercut's and a wooden panel's; the weld's: kaynak ağzı, its type Oluk (never *çizgi*, a line, nor *çukur*, a pit; mitcad#7614) |
| seam; scarf seam (print settings) | dikiş: Corner Seam: Köşe Dikişi, Own Seam: Kendi dikişi; a part's own seam that is welded: ek yeri; Scarf seam: Eğik bindirmeli dikiş, scarf length, gap, steps: eğik bindirme uzunluğu, aralığı, adımları (never *Diz*, a knee, nor *eşarp*, a headscarf; mitcad#7614) |
| rip; bead; smooth | yırtma (rip edge: yırtma kenarı); a sheet's bead: nervür, a router bit's: kordon, a weld's: kaynak dikişi; pürüzsüz (Smooth Mesh: Ağı yumuşat, Smooth Noise: Gürültüyü yumuşat) (never *Çıkar*, take out, *taş*, a stone, *boncuk*, a jewel, nor *sıcaklık*, a temperature; mitcad#7614) |
| casework; cabinet | dolap gövdesi (its button: Gövde); dolap; shelf pin: raf pimi; hinge: menteşe; drawer slide: çekmece rayı; a joint's slide: kayma (never *iş*, a job, *dava*, a law case, *durum çalışması*, a case study, *slayt*, a picture, *tekerlek*, a wheel, nor *pervane*, a propeller; mitcad#7614) |
| press fit; its interference; crush ribs | sıkı geçme: Press Fit Shape: Sıkı geçme şekli; press-fit hole: sıkı geçme deliği; the Hole panel's Interference: Sıkılık; crush ribs: ezilen nervürler, its Ribs: Nervürler, Rib Height: Nervür yüksekliği; a wing's rib is a kaburga (never *baskı*, *basınç*, pressure, *uygunlaştır*, nor *kabuk*, a shell; mitcad#7947) |
| interference (the inspection) | çakışma: Interference: Çakışma; an interference check: çakışma kontrolü; New, Run Interference: Yeni çakışma kontrolü, Çakışma kontrolünü çalıştır; an overlap that is accepted: örtüşme (never *karışıklık*, confusion, *müdahale*, *girişim*, *etkileşim* nor *etki*; mitcad#7947) |
| pin (a part) | pim: Pins: Pimler; Pin Diameter, Length: Pim çapı, uzunluğu; pin hole: pim deliği; output pin: çıkış pimi; pin ring: pim halkası (never *iğne*, a needle, *pin* nor *ip*, a thread; mitcad#7947) |
| second (in order) | ikinci: second distance: ikinci mesafe (never *saniye*, a second of time; mitcad#7947) |
| host name, host key; the BUILD host; solder mask | sunucu adı, sunucu anahtarı; BUILD ana bileşeni; lehim maskesi (never *konut*, a house, *konuk*, a guest, nor *döküm*, a casting; mitcad#7614) |
| preferences | tercihler; the window: Tercihler, with its case after an apostrophe (Tercihler'de); a path names the pages as the window shows them: Araçlar › Tercihler, Tercihler › Doku, Montaj, Senkronizasyon, AI Yardımcıları › Sohbet; Chat Preferences: Sohbet Tercihleri (never *Seçenekler*, options, *Seçimler*, selections, nor *Preferences*; mitcad#7877) |
| settings | ayarlar |
| command search | komut ara |
| edit lock; to release, hold, take, take over, hand over a lock | düzenleme kilidi, plural düzenleme kilitleri; bırakmak, tutmak, almak, devralmak, devretmek: Release Edit Lock: Düzenleme Kilidini Bırak; Release (Save First): Bırak (Önce Kaydet); Save, Finish and Release: Kaydet, Bitir ve Bırak; Release Without Saving, Sending: Kaydetmeden, Göndermeden Bırak; %1 was not released: %1 bırakılmadı; Nothing to release: Bırakılacak bir şey yok; Take the Edit Lock: Düzenleme Kilidini Al; Take Over: Devral; Keep Lock: Kilidi Tut; Edit Lock Details: Düzenleme Kilidi Ayrıntıları; idle: boşta; read-only: salt okunur (Open Read-Only: Salt Okunur Aç) (never *aç*, open, *yayınla*, publish, *açıkla*, explain, nor *düzenle kilidi*; mitcad#7875) |
| to release (a sketch's plane or point, a pattern's copy) | serbest bırakmak, as Free and Unfix: Release from Plane: Düzlemden serbest bırak; Release Plane: Düzlemi serbest bırak; Release from Pattern: Çoğaltmadan serbest bırak (never *uçaktan indir*, get off the airplane, nor *modelden çıkar*; mitcad#7875) |
| MitCad Cloud (in a sentence) | MitCad Cloud, its case after an apostrophe: MitCad Cloud'a, Cloud'da, Cloud'dan, Cloud'un; MitCad Cloud off: MitCad Cloud kapalı; MitCad Cloud notice: MitCad Cloud bildirimi; Open MitCad Cloud links: MitCad Cloud bağlantılarını aç; a path through the settings: Tercihler › MitCad Cloud; a point cloud stays nokta bulutu (never *MitCad Bulut*; mitcad#7875) |
| Links (the page of Preferences) | Bağlantılar (never *Sol*, the left side; mitcad#7875) |
| Computing | Hesaplanıyor: Computing preview: Önizleme hesaplanıyor; Computing inspection: İnceleme hesaplanıyor (never *bilgisayar*, a computer; mitcad#7875) |
| live updates; Live (their state) | canlı güncellemeler; Canlı: Live updates through %1: %1 üzerinden canlı güncellemeler; a broker's prefix: önek; the remote: uzak depo (never *derece*, a degree, *canlı haber*, live news, *%1'e kadar*, up to, *öncelik*, a priority, nor *uzaktan kumanda*, a remote control; mitcad#7875) |
| Kept Pieces; Pieces to Keep | Tutulan parçalar; Tutulacak parçalar (never *kaldırılmış*, removed; mitcad#7875) |
| Print Analysis | Yazdırma Analizi, in a sentence yazdırma analizi (never *Yazdır Analizi*, *basım* nor *baskı analizi*; mitcad#7875) |
| purge volume; to purge (filament) | temizleme hacmi, plural temizleme hacimleri: Purge Volumes: Temizleme Hacimleri; Set, Reset Purge Volumes: Temizleme Hacimlerini Ayarla, Sıfırla; Purge multiplier: Temizleme çarpanı; Purge into infill: Dolguya temizle (never *volum* nor *arıtma*, purification; mitcad#7875) |
| tag | etiket: Tags: %1: Etiketler: %1; Tag %1: Etiket %1 (never *Tags* nor *gün*, a day; mitcad#7875) |
| annotation: its names | Annotations: Açıklamalar; Annotate: Açıklama ekle; Model Annotations: Model açıklamaları; Capture and Annotate: Yakala ve açıklama ekle; a note stays not and a comment yorum (never *not*, *yorum* nor *annotasyon* for an annotation; mitcad#7858) |
| view (a drawing's, the 3D view) | görünüm: Base View: Temel görünüm; Section View: Kesit görünümü; parent view: üst görünüm; Named View: Adlandırılmış görünüm; Exploded View: Parçalanmış görünüm; Rendered view: Render edilmiş görünüm; Home view: Ana görünüm; the View menu: Göster; beside a view, a body's appearance is a malzeme görünümü (never *görüntü*, a picture, nor *görünüş*; mitcad#7858) |
| title block | antet: Edit Title Block: Anteti düzenle; Simple Title Block: Basit antet (never *başlık bloğu* nor *başlık bloku*; mitcad#7858) |
| MitCad Cloud; Discord; G-code | as they are written, declined with an apostrophe: MitCad Cloud'daki sayfa, Discord'da MitCad (never *NGC*, a star catalogue; mitcad#7874) |
| release, pre-release (of MitCad) | sürüm, ön sürüm: Releases: Sürümler; Pre-releases too: Ön sürümler de; Release Notes: Sürüm Notları; the release page and key: yayın sayfası, yayın anahtarı (never *yayınlandı*, was published, nor *serbest bırakma*, letting go; mitcad#7874) |
| datum elevation (a point cloud's volume) | referans yüksekliği: Datum Elevation: Referans Yüksekliği; above it, the cut: kazı; below it, the fill: dolgu (never *tarih*, a calendar date; mitcad#7874) |
| Show When | Ne Zaman Göster, its condition: Ne Zaman Göster koşulu (never *Show When*; mitcad#7874) |
| Live (a rendering's view) | Canlı: Live · resting: Canlı · beklemede (never *Derece*, a degree, nor *Yaşamak*, to live; mitcad#7874) |
| bill of materials | malzeme listesi |
| setup (CAM) | işleme kurulumu |
| operation (CAM) | işleme operasyonu |
| stock (CAM) | ham parça |
| workpiece | iş parçası |
| work coordinate system | iş parçası koordinat sistemi |
| fixture | bağlama düzeneği |
| tool | takım |
| tool holder | takım tutucu, a holder alone: tutucu: Holder Code: Tutucu kodu; Holder Size: Tutucu boyutu; Save as Holder: Tutucu olarak kaydet; Show Holder: Tutucuyu göster; gauge length: ölçü uzunluğu; who holds an edit lock: kilidi tutan kişi (never *sahip*, an owner, *tutma*, holding, *taşıyıcı*, a carrier, nor *fırsat*, a chance; mitcad#7856) |
| stick-out; neck (a tool's) | çıkıntı boyu; boyun: Neck Diameter: Boyun çapı; Neck Length: Boyun uzunluğu (never *Çık!*, get out, nor *boğaz*, a throat, which is a weld's, a worm wheel's and a pump casing's; mitcad#7856) |
| toolpath | takım yolu |
| feed rate | ilerleme hızı |
| spindle speed | iş mili devri |
| live tool; sub-spindle | tahrikli takım: Highest Live Tool Speed: En yüksek tahrikli takım devri; Live Tool Forward, Reverse, Stop: Tahrikli takım ileri, ters, dur; live on the face: alında tahrikli takım; karşı iş mili: Hand Over to the Sub-Spindle: Karşı iş miline devret (never *canlı* or *yaşayan araç*, a living vehicle, nor *alt çekirdek*, a lower core; mitcad#7858) |
| shank (a tool's) | sap: Shank Diameter: Sap çapı; a bolt's shank is its gövde, and beside the bolt's own body its gövde kısmı, the body then its katı gövde (never *ayak*, a foot, *şaft* nor *Shank*; mitcad#7858, mitcad#7876) |
| jerk (print settings) | sarsım: Default Jerk: Varsayılan sarsım; Outer, Inner Wall Jerk: Dış, İç duvar sarsımı; Travel Jerk: Boşta hareket sarsımı (never *şaka*, a joke, *serseri*, a vagabond, nor *pislik*, dirt; mitcad#7858) |
| end mill; its kinds | parmak freze: flat: düz uçlu; ball: küresel uçlu; bull nose: köşe radyuslu; in a list: düz uçlu, küresel uçlu veya köşe radyuslu parmak freze (never *son freze*, a last mill, *top*, a ball to play with, nor *boğa burunlu*; mitcad#7631) |
| the other milling tools | chamfer mill: pah kırma frezesi; engraving cutter: gravür takımı; engrave mill: gravür frezesi; tapered mill: konik freze; slot mill: kanal frezesi; radius mill: radyus frezesi; lollipop mill: boyunlu küresel freze; dovetail mill: kırlangıç kuyruğu frezesi (the joint: kırlangıç kuyruğu, never *kuğu kuyruğu*, a swan's tail, nor *kuyruklu yıldız*, a comet); the router's chamfer bit: pah frezesi; thread mill: diş frezesi; cutter: kesici, Cutter's Walls: Kesicinin duvarları (never *fabrika*, a factory, *değirmen*, a grain mill, *iplik*, yarn, *çekirdek*, a core, nor *onaylama*, approval; mitcad#7631) |
| Sheet Walls; Square to Sheet | Sac duvarları; Saca dik (never *yaprak*, a leaf, nor *kare*, the shape; mitcad#7631) |
| set screw | tespit vidası, plural tespit vidaları: Set Screw Count, Size, Position: Tespit vidası sayısı, boyutu, konumu (never *Screw*; mitcad#7631) |
| Side | Taraf: Side 1: Taraf 1; Two Sides: İki taraflı; Near, Far Side: Yakın taraf, Uzak taraf; Sketch Side: Çizim tarafı; side one, two (an import's message): birinci, ikinci taraf; a force's, a face's or a view's side: yan (YZ (side): YZ (yan)) (never *Sayfa*, a page, nor *yüzlü*, faced; mitcad#7631) |
| Laser Sheet | Lazer levha (never *yazı*, a text, nor *kağıt*, paper; mitcad#7631) |
| Start Offset | Başlangıç ötelemesi (never *ortaklık*, a partnership; mitcad#7631) |
| slit | yarık: Slit Length, Width, Gap: Yarık uzunluğu, genişliği, aralığı (never *çizgi*, a line; mitcad#7631) |
| suppress, unsuppress, suppressed | bastır, bastırmayı kaldır, bastırılmış: Suppress When…: Ne Zaman Bastır… (never *bağımsız*, independent, *bağışla*, forgive, nor *baskıla*; mitcad#7631) |
| Translate (a move); a transform's translation | Doğrusal taşı, Translate Along: Yön boyunca taşı; beside a rotation in a transform: bir dönme ve bir öteleme (never *çevir* or *çeviri*, a text's translation; mitcad#7631) |
| torch (plasma) | torç: plazma torcu (never *meşale*, a flaming torch; mitcad#7631) |
| Sketch Fillet; Sketch Chamfer | Çizim radyusu; Çizim pahı; a message that names the command names it so (never *Filet* or the English name; mitcad#7631) |
| stepdown | paso derinliği |
| stepover | yanal adım |
| roughing | kaba işleme |
| finishing | finiş işleme |
| pocketing | cep işleme |
| drilling | delik delme |
| stock to leave | işleme payı |
| postprocessor | son işlemci |
| shot (Render workspace) | çekim; Pick Up: Görünümü al; Look Through: Kameradan bak (never *atış*, a gunshot; mitcad#4876) |
| orientation cube | yön küpü. Face labels in FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM order are ÖN, ARKA, SOL, SAĞ, ÜST, ALT. |
| Stock Detail (Simulate's Display menu) | Ham Parça Ayrıntısı (Coarse, Normal, Fine: Kaba, Normal, İnce); the advice names the menu as Göster ▸ Ham Parça Ayrıntısı ▸ İnce (never *stok*, an inventory, nor *Kalın*, thick; mitcad#5198) |
| Rolled (a flange's and a hem's form) | Kıvrık (never *Çevirildi*, was turned; mitcad#5198) |
| stock (cut list); the stock in CAM texts | ham parça in every CAM and cut-list text; stock sheet: ham parça levhası; stock length: ham parça boyu (Stock Lengths: Ham parça boyları); stock piece and stock bar: ham parça çubuğu; stock body: ham parça gövdesi; stock top, bottom: ham parça üstü, altı; Stock Contours: Ham parça konturları; Leftover Stock: Kalan işleme payı; a supplier's stock stays *stokta*; the turning field Plunge: Dalış, Don't plunge: Dalma yok, Tool geometry: Takım geometrisi; Edit Tool: Takımı Düzenle (never *stok*, an inventory, nor *depo*, a store, for the stock; mitcad#5354) |
| Free (a choice: a loft's end, the turning Plunge, a domain); free (technical) | Serbest: Plunge Free: Dalış: Serbest; Free Move: Serbest hareket; free motions, edges, curves: serbest hareketler, kenarlar, eğriler; free-form: serbest biçimli; degree of freedom: serbestlik derecesi; Free Pattern: Çoğaltmayı serbest bırak; a project free of charge: Ücretsiz (never *Özgür*, liberty; mitcad#5364) |
| Step Down (an operation's field) | Paso derinliği, the stepdown's word; a text that quotes the field quotes Paso derinliği (never *Adım atın.*, take a step, *Adım aşağı* or *Düşüş*; mitcad#5364) |
| grain (wood, a panel, a sheet, a nest) | lif yönü: Grain, Grain Direction: Lif yönü; Along the grain: Lif yönünde; Set, Clear Grain Direction of: Lif yönünü ayarla:, Lif yönünü kaldır:; Grain: along its height: Lif yönü: yüksekliği boyunca (never *Tohum*, a seed, *tane*, *tahıl*, *toz* or *çekirdek*; mitcad#5364) |
| Post Process (the command) | Son işlem, also its ribbon label (Post Process…: Son işlem…); a text that quotes the command quotes Son işlem; the program it runs is the son işlemci (never *Süreci Gönder*, send the process, nor *G kodu oluştur* for the command; mitcad#5364) |
| As-Built Joint; Animate Joint | Yerinde bağlantı (its button: Yerinde); Bağlantıyı canlandır (its button: Canlandır). A joint of an assembly is bağlantı in every text (never *birleşme*, *eklem* or *ortak*; mitcad#7592) |
| motion study; motion link | hareket çalışması, the Motion Studies folder: Hareket Çalışmaları (never *bilim*, a science); hareket bağlantısı (never *hareketli bağlantı*, a moving joint; mitcad#7592) |
| history (a design's, a project's, the chat's, a part's features') | geçmiş: Version History: Sürüm Geçmişi; Message History: Mesaj Geçmişi; History list: Geçmiş listesi; Discard History: Geçmişi Sil; feature, design history: unsur, tasarım geçmişi; a history state: geçmiş durumu (never *tarih*, a calendar date, *hikaye*, a story, nor *iptal*, canceling, for discarding it; mitcad#7868) |
| version; release (of a design) | sürüm, plural sürümler: Save as New Version: Yeni Sürüm Olarak Kaydet; format version: biçim sürümü; a version marked as a release: yayın, the current one: mevcut yayın (never *versiyon*; mitcad#7868) |
| to push (versions, a library, to a git remote) | göndermek: Pushed to the remote: Uzak depoya gönderildi; Pushed to %1: %1 hedefine gönderildi; %1 to push: gönderilecek %1; Nothing to push: Gönderilecek bir şey yok; Not pushed: Gönderilmedi; Last push: Son gönderme; Pushed the library: Kütüphane gönderildi; to fetch: almak (never *itmek*, to shove, which a force and an extrusion do, *çekmek*, to pull, *baskı yapmak*, to press, nor *iğne*, a needle; mitcad#7899) |
| letter (a datum's, a view's, a revision's) | harf: Letter: Harf; Letter Height: Harf yüksekliği (never *mektup*, a letter that is posted; mitcad#7868) |
| cast iron | dökme demir: Cast Iron: Dökme Demir; Gray cast iron: Gri dökme demir (never *çelik*, steel; mitcad#7868) |
| Feature Control Frame | Unsur Kontrol Çerçevesi, in a sentence unsur kontrol çerçevesi (never *çember*, a circle; mitcad#7868) |
| Minimum Gap, Minimum Gap 2; Narrow Gaps; Gap Search; Middle of Gap; Corner Gap | Asgari Aralık, Asgari Aralık 2; Dar Aralıklar; Aralık Araması; Aralığın ortası; Köşe Açığı, in a sentence köşe açığı: Spacing is Boşluk, so these are no boşluk; a clear space stays one (Ring Gap: Halka boşluğu; Door Gap: Kapı boşluğu) (never *Gap*, *ara* nor *minimum boşluk*; mitcad#7868) |
| guide curve, rail, surface (a pattern's, a sweep's, a loft's, a wing's end's); guided point | yönlendirici eğri, ray, yüzey: Guide Curve: Yönlendirici Eğri; Guide Type: Yönlendirici Tipi; the guide: yönlendirici; Guided Point: Yönlendirilen Nokta; a wing's end, Guided: Yönlendiricili, its Leading, Trailing Guide: Hücum, Firar kenarı yönlendiricisi; Rail, Rails: Ray, Raylar; Rail Point: Ray Noktası. An alignment guide, a construction plane's guide line and the user guide are kılavuz, as is a tap (never *rehber*, *kılavuz eğri*, *Rails* nor *demiryolu*, a railway; mitcad#7868, mitcad#7937) |
| Pipe | Boru; piping: boru tesisatı (never *Pipe*; mitcad#7868) |
| Preview | Önizleme: Preview: %1: Önizleme: %1; a fastener: bağlantı elemanı (never *Erişim tarihi*, a web citation's access date; mitcad#7868) |
| Kind (a field) | Tür; All kinds: Tüm türler (never *Çocuk*, a child; mitcad#7634) |
| screw | vida, plural vidalar: Screw Size, Standard, Diameter: Vida boyutu, standardı, çapı; forming screw: diş çeken vida (never *Çubuk*, a rod, nor *Screw*; mitcad#7634) |
| fastener | bağlantı elemanı, plural bağlantı elemanları (the button of Fasteners: Bağl. elemanı) (never *iğne*, a needle; mitcad#7948) |
| offset (geometry) | öteleme: Offset Plane: Öteleme düzlemi; X, Y, Z Offset: X, Y, Z ötelemesi; First, Second Offset: Birinci, İkinci öteleme; Target Offset: Hedef ötelemesi; Offset Face, Surface: Yüz, Yüzey öteleme; Profile Offset: Profil ötelemesi; Chamfer Tip Offset: Pah ucu ötelemesi; Offset Section: Kademeli kesit (never *ortaklık*, a partnership, *ortak*, a partner, nor *değişim*, a change; mitcad#7634) |
| offset (a machine control's register) | ofset: Work Offset: İş parçası ofseti; tool length offset: takım boyu ofseti; Offset Number: Ofset numarası (never *ortaklık*; mitcad#7634) |
| chamfer (its fields); fillet | pah: Chamfer Size, Type, Angle, Width: Pah boyutu, tipi, açısı, genişliği; Chamfer Ends: Pahlı uçlar; Corner Chamfer: Köşe pahı; 2D Chamfer: 2B pah kırma; fillet: radyus, Root Fillet: Dip radyusu (never *çizgi*, a line, *çevreleme*, *camfer* nor *filet*; mitcad#7634) |
| sheet (sheet metal); a drawing's sheet | sac: Sheet Rules: Sac kuralları; Sheet Thickness: Sac kalınlığı; Sheet Parts: Sac parçalar; Sheet Cut: Sac kesme (never *sayfa*, a page, which is a drawing's sheet, nor *yazı*, a text); Cut Sheet: kesim planı (mitcad#7634) |
| housing (a gear's, a spindle's); Housing Joint | muhafaza; Muhafaza bağlantısı (never *konut*, a home; mitcad#7634) |
| Tear, Teardrop (sheet metal) | Yırtık, Damla; Legacy Tear Slot: Eski yırtık yarığı (never *göz yaşı*, a tear of the eye; mitcad#7634) |
| Right (a side); a right angle | Sağ; dik açı (never *Doğru*, correct; mitcad#7634) |
| tap; its drill | kılavuz; tap drill: kılavuz deliği matkabı, the hole it makes: kılavuz deliği (Tap Drill Dia., Depth: Kılavuz deliği çapı, derinliği); left, right hand tap: sol, sağ kılavuz (never *Bul*, find, *Tap* nor *dokun*, touch, which is a tap on a trackpad; mitcad#7643) |
| the hole-making and turning tools | drill: matkap (the operation: Delik delme); spot drill: punta matkabı; reamer: rayba; boring head: delik büyütme kafası; boring bar: delik büyütme barı; turning tool: torna takımı; parting tool: parça kesme takımı; threading tool: diş açma takımı; probe: prob (never *Yere dök*, pour on the floor, *sıkıcı*, dull, *delik tornalama çubuğu*, *Konu aracı*, a topic's tool, nor *Reamer*; mitcad#7643) |
| Drill Tip Through Bottom | Matkap ucu alttan çıksın, the option and every message that names it (never *Alttan İğne*, a needle from below; mitcad#7948) |
| roughness (a surface's, an appearance's) | pürüzlülük (never *karışıklık*, confusion; mitcad#7948) |
| flute (a cutter's) | kesici ağız: Flute Length: Kesici ağız boyu; Flutes, a count: Kesici ağız sayısı (never *flüt*, which is a corrugated board's flute, *kesici ağız uzunluğu* nor *kesici uç*, an insert; mitcad#7643) |
| facet; Faceted Solid | düz yüzey parçası, as in the lofted flange's row: Facets: Düz yüzey parçaları; Facets By: Düz yüzey parçası ölçütü; Chord Tolerance: Kiriş toleransı; Faceted Solid (a mesh's conversion): Düz yüzlü katı (never *Yüzler*, the word of Faces, *Yüzlü Solid*, *yüzeyli katı* nor *akor*, a chord in music; mitcad#7643) |
| slicer | dilimleyici: Send to Slicer: Dilimleyiciye gönder (its button: Dilimleyiciye); Import from Slicer: Dilimleyiciden içe aktar; Slicer default: Dilimleyici varsayılanı; Slicer Program: Dilimleyici programı; the products' names stay (never *Slicer*, *bölücü*, a divider, *parçalayıcı*, a shredder, nor *parçacık*, a particle; mitcad#7643) |
| Link to Assembly; Assemble; assembled | an assembly is montaj in every text: Link to Assembly: Montaja bağla; Assembly Pose: Montaj pozu; Update, Repair Assembly Projections: Montaj projeksiyonlarını güncelle, onar; sub-assembly: alt montaj; the Assemble group: Monte et; assembled: monte edilmiş (Show Assembled: Monte edilmiş göster) (never *toplama*, an addition, *toplantı*, a meeting, *kuruluş*, an organization, *topluluk*, a community, nor *Topla*, add up; mitcad#7643) |
| Show Flat Pattern; Show Flat | Sac açınımını göster; Açınımı göster (Export Flat Pattern's button: Açınım DXF) (never *Düzgün Desen Göster*, show a regular pattern, nor *Düzgün göster*; mitcad#7643) |
| export | the verb dışa aktar, the noun dışa aktarma, exported: dışa aktarılan (what was exported), dışa aktarıldı (it was): Export…: Dışa aktar…; Export Drawing: Teknik resmi dışa aktar (its button: Resmi aktar); Export Drawing Pack: Teknik resim paketini dışa aktar; Export Snapshot: Anlık görüntüyü dışa aktar (its button: Görüntü aktar); Export Turntable: Döner tablayı dışa aktar (its button: Dönüşü aktar); Export Nest PDF: Yerleşim PDF'ini dışa aktar (its button: Yerleşim PDF'i); Export Machine: Makineyi dışa aktar; Export Settings: Ayarları dışa aktar (never *İhraç Et* nor *ihracat*, goods sold abroad; mitcad#7643) |
| die line (board) | bıçak izi: Export Die Line: Bıçak izini dışa aktar (its button: Bıçak izi) (never *döküm hattı*, a casting line, nor *die hattı*; mitcad#7643) |
| remote (a git repository's) | uzak depo, plural uzak depolar: Remote Repository: Uzak Depo; Git Remote: Uzak Git Deposu; a git remote in a sentence: uzak git deposu; on the remote: uzak depoda; the remote is busy: uzak depo meşgul; a remote branch: uzak dal; a load applied from a distance stays uzak yük; the commands `mitcad-cli remote …` stay as typed (never *uzaktan kumanda*, a remote control, *uzaktan erişim*, remote access, nor *uzak* alone; mitcad#7877) |
| read-only | salt okunur, in every text: Open Read-Only: Salt Okunur Aç; it is open read-only: salt okunur açık (never *sadece okunabilir*, *sadece oku* nor *yalnızca okunabilir*; mitcad#7877) |
| prime tower; prime volume (print settings) | hazırlama kulesi, as Prime all filaments has hazırla: Prime tower width: Hazırlama kulesi genişliği; brim width: kenar genişliği; rib width: feder genişliği; rib wall: federli duvar; hazırlama hacmi; what is purged on it is temizleme (never *baş kulesi*, *başlangıç kulesi*, *başak kulesi*, an ear of grain, *ana kule*, *kubbe*, a dome, nor *Prime Tower*; mitcad#7877) |
| Edit in Place; Finish Edit in Place | Yerinde Düzenle; Yerinde Düzenlemeyi Bitir; in a sentence: önce Yerinde Düzenle'yi bitir; edited in place: yerinde düzenlenen (never *Düzenlemeyi Yerinde Bitirin*, *yerine düzenleme* nor *yer değiştirme*, a displacement; mitcad#7877) |
| Sync; to sync | Senkronizasyon, the command, the page and the noun: Sync takes them: Senkronizasyon onları alır; Stop Syncing: Senkronizasyonu Durdur; senkronize etmek: Sync Now: Şimdi senkronize et; Not synced yet: Henüz senkronize edilmedi; the command `mitcad-cli sync` stays as typed (never *Sync*, *sinkronizasyon* nor *eşitleme*; mitcad#7877) |
| release key (MitCad's) | yayın anahtarı (never *serbest bırakma anahtarı*, a key for letting go, nor *yayınlama anahtarı*; mitcad#7877) |
| Community (MitCad Cloud's; its gallery, library and tree) | Topluluk, with its capital wherever the English has one: Community gallery: Topluluk galerisi; Community library: Topluluk kütüphanesi; Community tree: Topluluk ağacı; Insert from Community: Topluluktan Ekle; Browse Community: Topluluğa Göz At; Submit to Community Library: Topluluk Kütüphanesine Gönder; the community's publications: topluluğun yayınları (never *Toplum*, society as a whole, *Community* nor the plural *Topluluklar*; mitcad#7943) |
| string (text in a file); crush rib; pin; first, third angle (a drawing's projection) | dize, plural dizeler; ezilen nervür: Crush Ribs: Ezilen nervürler; Rib Height: Nervür yüksekliği; the interference of a press fit: sıkılık; pim; Birinci Açı, Üçüncü Açı, in a sentence: birinci açı izdüşümü (never *iplik*, yarn, for a string or a pin, *kabuk*, a shell, for a rib, nor *ilk açı*; mitcad#7944) |
| Swap Fastener; Swap | Bağlantı elemanını değiştir, a fastener being a bağlantı elemanı in every text and message (its button: Eleman değiştir); Değiştir (never *Değişken*, a variable, nor *bağlayıcı*, a connector, *bağlantı*, a joint, *kapatıcı* or *çanta* for the fastener; mitcad#7952) |
| nail | çivi (never *Nail*; mitcad#7952) |
| Coat; Coat roughness (an appearance's) | Kaplama; Kaplama pürüzlülüğü (never *Palto* nor *Manto*, clothes, *kalınlık*, a thickness, *sertlik*, a hardness, nor *kırışıklık*, a wrinkle; mitcad#7952) |
| Break-Through Depth | Çıkış derinliği, the field and every message that names it (never *Açılış Derinliği*, an opening's depth; mitcad#7952) |
| connector (it joins profiles or split pieces); junction | bağlayıcı, its button too: Connector Points: Bağlayıcı noktaları; Connector direction: Bağlayıcı yönü; outer connector: dış bağlayıcı; birleşim noktası (never *bağlantı*, the assembly's joint, *bağlantı noktası*, a joint's point, *bağlantı elemanı*, a fastener, nor *konnektör* for the connector; nor *birleşme*, *birleşim yeri*, *yönlendirme*, a routing, or *kavşak*, a crossroads, for the junction; mitcad#7953, W-67) |
| member (of a frame, a wall; a timber) | eleman, plural elemanlar: timber member: ahşap eleman; the frame's members: çerçeve elemanları; a post: direk, its base: direk tabanı; driven into timber: ahşaba vidalanır veya çakılır (never *üye*, a member of a club, nor *posta*, the mail; W-67) |
| host (the member a timber is fastened to) | taşıyıcı eleman (never *ordu*, an army; mitcad#7953) |

### Vietnamese (vi)

Proposed (mitcad#5655), from the glossary contributed in
mitcad/Mitcad#1725; to be confirmed by the approver.

Use standard Vietnamese with sentence case: only the first letter of a name,
a label or a sentence is a capital ("Khôi phục bố cục mặc định"), never each
word's; a command's name quoted in a sentence keeps its first capital. A text
that starts in small letters in English does so in Vietnamese. Commands are
short verb phrases or nouns ("Chọn một cạnh"). The user is not addressed
where the sentence does without it, and is *bạn* where it does not. Units
stay as written (`mm/min`, not mm/phút). Qt uses one numerus form for
Vietnamese, and the counted noun takes no plural word after a number, as in
`%n mặt`.

Vietnamese is written in Latin letters with diacritics, which the interface
fonts have: it needs no font of its own. The pinned Qt release has no
Vietnamese QtBase catalogue (so the setup scripts ask for none). MitCad
builds `qt_dialogs_vi.ts` into `qtbase_vi.qm` for standard dialogs and
buttons. A catalogue provided by Qt takes precedence.

| English | Vietnamese (vi) |
|---|---|
| design | thiết kế; design file: tệp thiết kế |
| project | dự án; the sketch command Project: Chiếu, projected geometry: hình học đã chiếu |
| component | thành phần; subcomponent: thành phần con |
| occurrence | bản thể |
| body | thân; solid body: thân đặc; surface body: thân bề mặt; mesh body: thân lưới; the Solid tab: Khối đặc |
| feature | đặc trưng |
| sketch | phác thảo; Finish Sketch: Hoàn tất phác thảo; sketch block: khối vẽ phác thảo |
| face | mặt |
| surface | bề mặt; offset surface: mặt cách đều; swept surface: mặt quét |
| edge | cạnh; edge loop: vòng cạnh |
| vertex | đỉnh |
| profile | biên dạng; closed, open profile: biên dạng kín, hở |
| plane | mặt phẳng; construction plane: mặt phẳng dựng hình; midplane: mặt phẳng giữa |
| axis | trục |
| origin | gốc tọa độ |
| construction (geometry) | dựng hình; construction geometry: đối tượng dựng hình |
| constraint | ràng buộc; fully constrained: ràng buộc đầy đủ; overconstrained: thừa ràng buộc |
| Fix (a constraint); Freeze Projection, Freeze in Place | cố định: Fix/Unfix: Cố định/Bỏ cố định (never *sửa*, to repair, nor *đóng băng*, which is a layer's Freeze only) |
| dimension | kích thước; driving, driven dimension: kích thước điều khiển, kích thước tham khảo |
| degree of freedom | bậc tự do |
| parameter | tham số; user parameter: tham số người dùng |
| expression | biểu thức |
| extrude | đùn |
| revolve | xoay tạo khối |
| sweep | quét |
| loft | nối tiết diện |
| fillet | bo tròn; a gear's root fillet: bo chân răng |
| chamfer | vát mép |
| shell | tạo vỏ mỏng |
| draft (of a face) | độ dốc, Draft: Tạo độ dốc; draft angle: góc thoát khuôn (never *bản vẽ*, a drawing; *bản nháp* only for a draft project of the Community) |
| rib; web (a solid's, a cell grid's) | gân tăng cứng; vách (never *web* or *mạng*, the World Wide Web) |
| hole; counterbore, countersink | lỗ; khoét bậc, khoét côn |
| Fine, Normal, Coarse (a hole's fit) | Mịn, Trung bình, Thô; Normal as a direction: Pháp tuyến (never *Trung bình* there); a Close fit: Khít (never *Đóng*, the button) |
| thread | ren; tapped hole: lỗ có ren; thread pitch: bước ren; cosmetic thread: ren quy ước (never *thẩm mỹ*, beauty) |
| pattern; mirror; trim | sao chép theo mẫu; lấy đối xứng; xén |
| suppress, unsuppress | tạm tắt, bật lại |
| spline | đường cong nội suy; the drawing command and its label: Đường spline |
| conic; datum | đường cônic (never *hình nón*, a cone); chuẩn (never *dữ liệu*, data) |
| mesh | lưới; Combine Meshes: Kết hợp lưới |
| assembly | cụm lắp; subassembly: cụm lắp con (never *hội*, an assembly of people) |
| joint (assembly) | khớp; joint origin: gốc khớp; as-built joint: khớp tại vị trí hiện tại; rigid group: nhóm cứng; animate: chạy hoạt ảnh |
| exploded view | hình tách cụm; Explode Block, Explode Text: Phá khối vẽ, Phá chữ |
| drawing; drawing book; drawing sheet | bản vẽ; tập bản vẽ; tờ bản vẽ |
| title block; balloon | khung tên; số vị trí (never *bóng bay*, a toy) |
| hatching | gạch mặt cắt |
| section view; detail view; base view | hình cắt; hình trích; hình chiếu gốc |
| layer; freeze, thaw (a layer) | lớp; đóng băng, rã băng |
| bill of materials; cut list | bảng kê vật tư; bảng kê cắt |
| sheet metal; sheet; flat pattern | kim loại tấm; tấm; hình trải |
| bend; bend allowance; bend relief | uốn; chiều dài cung uốn; rãnh thoát uốn |
| flange; hem; bead | mép gấp (sheet metal only; a bearing's or a pulley's flange: vành bích); gấp mép; gân dập (a weld bead: mối hàn; never *hạt*) |
| Sheet Parts, Build (the tabs) | Chi tiết dạng tấm, Dựng khung |
| member (framing); panel (wood) | thanh kết cấu; tấm (never *bảng điều khiển*, a control panel) |
| grain | vân: Grain Direction: Hướng vân (never *hạt*, a particle) |
| board feet | board feet, kept: no such unit is used in Vietnam (never *ván ép*, plywood) |
| Flex (the tool and what it lays) | Flex |
| weld types | Fillet: Hàn góc (also in the drawing's weld symbol; the edge rounding is Bo tròn); Plug or Slot: Hàn nút hoặc hàn rãnh; Spot: Hàn điểm; Seam: Hàn đường; Stake: Hàn xuyên (never *cọc*, a stake in the ground); Flare V, Flare Bevel: Hàn loe chữ V, Hàn vát loe |
| gears | bánh răng; Spur: Răng thẳng (never *gai*, a thorn); Helical: Răng nghiêng; Herringbone: Răng chữ V; bevel gear: bánh răng côn (never *vát*); crown gear: bánh răng mặt đầu; lantern gear: bánh răng chốt; ring gear: bánh răng trong; worm, worm wheel: trục vít, bánh vít (never *sâu*, an animal); Rack: Thanh răng (never *giá đỡ*, a shelf); involute: thân khai (never *xoắn ốc*, a spiral) |
| mesh (gears) | ăn khớp (never *lưới*, a net) |
| setup (CAM) | thiết lập: New Setup: Thiết lập mới; Setup Sheet: Phiếu thiết lập; the program's settings are *cài đặt*, never *thiết lập* |
| operation (CAM) | nguyên công (never *thao tác*, an action of the hand) |
| stock (CAM and cut lists); Stock Detail | phôi; Độ mịn phôi (Coarse, Normal, Fine: Thô, Thường, Mịn); the advice names the menu as it reads (never *tồn kho*, an inventory; *chi tiết* is a machine part) |
| Stock to Leave; Step Down; Stepover | Lượng dư để lại; Chiều sâu lớp cắt; Bước ngang |
| heights (CAM) | Safe Height (the setup's): Chiều cao an toàn; Clearance Height (an operation's): Chiều cao di chuyển (never *Chiều cao an toàn*, the setup's); Retract Height: Chiều cao rút dao; Feed Height: Chiều cao bắt đầu chạy dao; Ramp Clearance Height: Chiều cao bắt đầu xuống dao xiên (W-965) |
| tool (CAM) | dao: Tool Library: Thư viện dao; tool holder: đầu kẹp dao; live tool: dao chủ động; a cutting insert: mảnh dao (never *chèn*, the command); a program's tool stays *công cụ* |
| tool crib (CAM) | kho dao: Add to Crib: Thêm vào kho dao (never *cũi*, a cot, nor *giá đỡ*) |
| toolpath; feed rate; spindle speed | đường chạy dao; lượng chạy dao; tốc độ trục chính |
| roughing; finishing; rest machining | gia công thô; gia công tinh; gia công phần dư |
| turning (lathe) | tiện: Turn Facing: Tiện mặt đầu; Turn Roughing: Tiện thô; Turn Finishing: Tiện tinh; Grooving: Tiện rãnh; Parting Off: Tiện cắt đứt (never *xoay*, rotating) |
| router (CNC); router bit; Router Edge | máy phay CNC; mũi phay; Phay cạnh (never *bộ định tuyến*, a network router) |
| Post Process; postprocessor | Hậu xử lý; bộ hậu xử lý; to post: xuất mã G (never *đăng*, to publish) |
| nest, nesting | xếp: Nest Parts: Xếp chi tiết; a nest: bản xếp (never *tổ*, a bird's) |
| fixture; turret (lathe); holding tab | đồ gá; đài dao (never *tháp pháo*, a tank's); cầu giữ |
| appearance; material | diện mạo; vật liệu |
| shot (Render workspace) | góc chụp; Pick Up: Lấy mẫu; Look Through: Nhìn qua camera (never *bắn*, a gunshot, nor *cảnh quay*, footage) |
| turntable | bàn xoay |
| orientation cube | khối định hướng; its faces, in capitals: TRƯỚC, SAU, TRÁI, PHẢI, TRÊN, DƯỚI (FRONT, BACK, LEFT, RIGHT, TOP, BOTTOM) |
| Browser; Timeline | Cây mô hình; Lịch sử dựng hình |
| preferences; settings | tùy chọn; cài đặt |
| command search | tìm lệnh |
| library | thư viện |
| geometry kernel | nhân hình học (never *hạt nhân*, a nucleus) |
