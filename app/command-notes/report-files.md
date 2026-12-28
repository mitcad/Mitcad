<!-- SPDX-License-Identifier: MIT -->
# Send Feedback: the imported files, and files for a sent report (mitcad#7096)

An assembly's fault is often in a part's file, which the report did not
have. A report to MitCad Cloud now takes all the files an assembly's import
read, and a report already sent takes more files.

## The imported files

- **What is remembered** (`MainWindow::noteImportedFrom`,
  `report::setImportedFiles`): the import report's `files` with their
  `path` and `saved` path, and how many had none (missing). Only the
  imports of `.iam`, `.sldasm` and `.asm` list them.
- **The form** (`FeedbackDialog::setImportedFile`): to MitCad Cloud the
  tile `feedbackImported` is **The imported files** (Alt+M), its line
  `report::importedFilesText`: "667 files, 233 MB", with ", 2 missing" when
  some are left out (`report::importedFilesNow` counts them on the disk,
  each once). On and off as the imported file is. To the issue list the
  tile stays The imported file and the assembly's own file goes alone; its
  tooltip says so. Logs `Feedback imported files: <n> files, <n> bytes, <n>
  left out`.
- **The preview** says "packed when sent": the size is known only then, so
  no limit is checked before. Logs `Report section imported: <n> files, <n>
  bytes, packed when sent`.
- **Send** (`ReportCenter::deliverToCloud`): `feedback_send` with
  `imported_files`
  ([MitCad Cloud: files with a report](../../core/model-api/src/reference/documents.md#mitcad-cloud-files-with-a-report)),
  packed and sent on the task's thread. The form hides, the progress
  (`cloudReportProgress`) is not modal and the window takes input; another
  Send Feedback meanwhile is a hint. Canceled, or Back to the Report: the
  form shows again with its draft (`Send Feedback: the form shows again
  with its draft`). Logs `Cloud report imported files: <n> packed, <n> left
  out, <n> bytes`.
- **Over the limit** once packed (`files_too_large`): the box
  `cloudFilesTooLarge` says both sizes, with **Send Without the Files** and
  **Back to the Report**. Logs `Cloud report files too large: <n> bytes
  packed, limit <n>`.

## My Reports: Add Files…

`MyReportsDialog` reads `feedback_policy` as it opens. With `issue_files`
true (`My reports: the service takes files`), every report of the user's
that is not a duplicate has the answer box, also when the team has not
written, with **Add Files…** (`myReportsAddFiles`, Alt+F) beside Send
Answer. Without it the dialog is as before.

- The files show as Send Feedback's chips (`report::showFileChips`,
  `myReportsFiles`), under them who sees them, in the words of the
  preview (`ReportPreviewDialog::privateText`).
- **Send Answer** with files is `feedback_add_files` (the text may be
  empty), without files `feedback_answer` as before. The bar
  `myReportsProgress` and **Cancel** show under the box; the list waits.
- Text and files not sent stay with their report while the dialog is open,
  also when another report is selected. After Cancel or a broken connection
  Send Answer goes on from where the upload stopped (its state in
  `reports/added`). Closed while it sends, the upload goes on and the
  status bar says how it ended.
- Logs `My reports files: <n>`, `My reports files sending: <n> files, <n>
  bytes`, `My reports files sent`, `My reports files not sent: <class>`.

File names are in none of these log lines.

Code: `app/report/ReportText.cpp`, `app/report/ReportDialogs.cpp`,
`app/report/ReportCloud.cpp`, `app/report/MyReportsDialog.cpp`,
`core/cloud/src/feedback/pack.rs`, `core/cloud/src/feedback/add.rs`,
`core/zip/src/stream.rs`.
Tests: `core/cloud/src/feedback/pack_tests.rs` (the zip's paths),
`core/cloud/src/tests/feedback_files.rs` (the commands against the
stand-in), `app/tests/feedback_imported.cpp` (the tile and the preview),
`tools/ui-feedback-imported-test.sh` step 7
(`tools/ui-scripts/feedback-imported-assembly.mitcad-ui`: three.iam of
test_exchange, over the limit, then sent and unpacked) and
`tools/ui-feedback-cloud-test.sh` (Add Files… in the shared steps, before a
reply, and not there without `issue_files`).
