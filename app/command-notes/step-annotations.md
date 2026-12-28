<!-- SPDX-License-Identifier: MIT -->
# Annotations of STEP AP242 files (mitcad#7236)

What is written and read is the model's: [Annotations in STEP AP242
files](../../core/model-api/src/reference/import-export.md#annotations-in-step-ap242-files).
Here is what the application asks and shows (`app/files/FileDialogs.cpp`,
`app/files/StepAnnotations.cpp`, `app/files/MainWindowFiles.cpp`).

**Export** (`file.export`; the type box is `exportType`): two check boxes
in the rows of the STEP types, shown only when the design has annotations.

- **Include annotations** (`exportAnnotations`): on for STEP AP242; off and
  disabled for STEP AP214, its tooltip *STEP AP214 has no place for
  annotations; choose STEP AP242*. A choice made stays while the type
  changes, and is not remembered for the next export.
- **Include hidden annotations** (`exportHiddenAnnotations`): off, shown
  when the design hides some.

They go to `export` as `annotations` and `hidden_annotations`. The log:
`Export dialog annotations: 4 shown, 1 hidden`, and the message and the log
line of the export end with the count written, `…, mm, 4 annotations`. What
is not in the file as data comes as the export's warnings.

**Import**: File › Import, File › Open and a drop ask **Import
Annotations** (`askStepAnnotations`, object name `importStepAnnotations`)
after the questions of the structure and of the place when `file_structure`
answers `annotations`: **Include Annotations** (default; Alt+A), **Bodies
Only** (Alt+B; `annotations` false) or Cancel, which imports nothing.
`--open` and MCP do not ask and take the annotations. The log:
`Import Annotations dialog opened: <file>`, `Import Annotations: include`,
`bodies only` or `cancelled`; the import's line ends
`, <n> annotation(s)`.

When the answer has `remarks`, **Import Report** (`showAnnotationReport`,
object name `annotationReport`) lists them: the verdict
(`annotationReportVerdict`), the counts (`annotationReportCounts`) and the
rows Status, Annotation, Note (`annotationReportRows`). The log:
`Import report annotations: <file>: <n> in, <n> as notes, <n> disagree,
<n> left out, <n> remarks`.

**Annotations window**: an annotation whose own number the geometry does
not have carries the warning symbol and says both numbers in its tooltip;
the log `Annotations disagrees <name>: <words>`.

Test: `tools/ui-step-annotations-test.py`, one registration for Linux,
Windows and macOS (`cmake/ui-tests/shared/ui-step-annotations.cmake`).
