#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""log-names.py on fixture sources and on this repository's own
(mitcad#6885)."""

import importlib.util
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "log-names.py"
SOURCE = "app/part/Part.cpp"
HEAD = "// SPDX-License-Identifier: MIT\nvoid Part::shown() {\n"
INFO = "  qInfo().noquote() << QStringLiteral"


class LogNames(lctest.Case):
    def places(self, files, *args):
        """The findings' `file:line` with the files written; a clean tree exits 0."""
        self.write(files)
        status, lines = self.check(CHECK, *(args or ("--all",)))
        findings = self.findings(lines)
        self.assertEqual(status, 1 if findings else 0, lines)
        return [line.split(": ")[0] for line in findings]

    def body(self, text):
        """The findings' lines, counted from the function's first."""
        found = self.places({SOURCE: HEAD + text + "}\n"})
        return [int(place.split(":")[1]) - 2 for place in found]

    def test_a_name_without_its_mark(self):
        for text in (INFO + "(\"Parameters window design cue: '%1' %2\").arg(designCueName(), dot);\n",
                     INFO + "(\"Opened %1\")\n                           .arg(QFileInfo(path).fileName());\n",
                     INFO + '("Tab closed: %1").arg(tabTitleOf(window));\n',
                     INFO + '("Project: %1").arg(m_project.name());\n',
                     '  qDebug() << "Saved" << m_fileName;\n',
                     INFO + '("Shown: %1").arg(design);\n',
                     INFO + '("Row selected: %1").arg(m_panel.keyOf(item));\n',
                     INFO + '("Row %1 to %2").arg(loggedRowKey(keyOf(item)), keyOf(over));\n',
                     INFO + '("%1 of %2").arg(logname::design(name), projectName);\n'):
            with self.subTest(text=text):
                self.assertEqual(self.body(text), [1])

    def test_a_variable_that_got_the_name_before(self):
        given = "  const QString name = QFileInfo(path).completeBaseName();\n"
        self.assertEqual(self.body(given + INFO + '("Imported %1").arg(name);\n'), [2])
        self.assertEqual(self.body(given + "  const QString name = tr(\"Part\");\n" + INFO + '("Made %1").arg(name);\n'), [])
        row = "  const QString key = keyOf(item);\n"
        self.assertEqual(self.body(row + INFO + '("Row selected: %1").arg(key);\n'), [2])
        self.assertEqual(self.body(row + INFO + '("Row selected: %1").arg(loggedRowKey(key));\n'), [])
        # Another function's variable of that name.
        self.assertEqual(self.body(given + "}\n\nvoid Part::made() {\n" + INFO + '("Made %1").arg(count);\n'), [])

    def test_an_errors_words(self):
        self.assertEqual(self.body(INFO + '("Links not checked: %1").arg(errorText(e));\n'), [1])
        self.assertEqual(self.body('  qWarning().noquote() << "Not read:" << errorText(e);\n'), [1])
        self.assertEqual(self.body(INFO + '("Catalog failed: %1").arg(cloudlibrary::errorText(answer));\n'), [1])
        # Beside a marked name.
        self.assertEqual(self.body(INFO + '("%1: %2").arg(logname::file(name), errorText(e));\n'), [1])
        self.assertEqual(self.body(INFO + '("Links not checked: %1").arg(logname::text(errorText(e)));\n'), [])

    def test_a_refusals_words(self):
        self.assertEqual(self.body(INFO + '("Share failed (%1): %2").arg(cls, errorMessageOf(answer));\n'), [1])
        self.assertEqual(self.body(INFO + '("Share failed (%1): %2")\n'
                                   "                 .arg(errorClassOf(answer), logname::text(errorMessageOf(answer)));\n"), [])

    def test_the_models_whole_text(self):
        """The three calls with the detail the plain message leaves out (mitcad#7046), one run for each."""
        for call in ("modelText(e)", "agentErrorText(e)", "errorDetailOf(answer)"):
            with self.subTest(call=call):
                self.assertEqual(self.body(
                    INFO + f'("Study of %1 refused: %2").arg(study, {call});\n'
                    + INFO + f'("Study of %1 refused: %2").arg(study, logname::text({call}));\n'
                    # A command's line for the log, which the panel writes.
                    f'  result.log = QStringLiteral("not previewed: %1").arg({call});\n'
                    f'  result.log += QStringLiteral("; %1").arg({call});\n'
                    f'  result.log = QStringLiteral("not previewed: %1").arg(logname::text({call}));\n'
                    f"  result.error = {call};\n"), [3, 4, 1])

    def test_words_a_function_gave_back(self):
        """In every file, known by the name (mitcad#7048): one body for every kind of name."""
        names = ("error", "refused", "refusal", "problem", "reason", "why", "message", "warning", "notice",
                 "m_messageText", "m_lastError", "loadError", "result.error", "run->failure", "m_host.lastError()",
                 "changeBlockedReason()", "e.what()",
                 'answer.value(QStringLiteral("error")).toString()', 'str(answer, "message")')
        text = HEAD + "".join(
            INFO + f'("Read again: %1").arg({name});\n' + INFO + f'("Read again: %1").arg(logname::text({name}));\n'
            + INFO + f'("Read again: %1").arg({name}.isEmpty() ? 0 : 1);\n' for name in names) + "}\n"
        self.assertEqual(self.places({SOURCE: text}), [f"{SOURCE}:{3 + 3 * at}" for at in range(len(names))])
        self.assertEqual(self.body(INFO + '("Read again: %1").arg(problems.join(QLatin1Char(\' \')));\n'), [1])

    def test_given_back_words_of_a_commands_line(self):
        self.assertEqual(self.body('  result.log = QStringLiteral("waiting: %1").arg(built.error);\n'
                                   '  result.log = QStringLiteral("waiting: %1").arg(logname::text(built.error));\n'
                                   '  result.log += QStringLiteral("; %1").arg(built.problems.size());\n'), [1])

    def test_given_back_words_that_hold_no_name(self):
        line = INFO + '("Read again: %1").arg('
        for text in ("  const int error = readAgain();\n" + line + "error);\n",
                     '  const char* reason = "hidden";\n' + line + "reason);\n",
                     "  const QString failure = errorClassOf(answer);\n" + line + "failure);\n",
                     "  } catch (const Standard_Failure& e) {\n" + line + "e.what());\n",
                     line + 'error.value(QStringLiteral("class")).toString());\n',
                     line + "file.errorString());\n"):
            with self.subTest(text=text):
                self.assertEqual(self.body(text), [])
        self.assertEqual(self.body("  } catch (const std::exception& e) {\n" + line + "e.what());\n"), [2])

    def test_a_line_that_tells_why(self):
        """The words after `refused:`, `notice:`, before a dialog's buttons, whatever their variable is called."""
        for line, given in (("Joint refused: %1", "{text}"), ("Rows not read (%1): %2", "cls, {said}"),
                            ("Panel notice: %1", "{text}"), ("Panel hint: %1", "{shown}"),
                            ("Feature remark: %1", "{note}"), ("Lock banner: %1", "{plain}"),
                            ("Run ended: %1", "{told}"), ("Import, last line: %1", "{line}"),
                            ("Lock dialog: %1 [Take Over, %2]", "{text}, other")):
            with self.subTest(line=line):
                bare = given.replace("{", "").replace("}", "")
                kept = given.replace("{", "logname::text(").replace("}", ")")
                self.assertEqual(self.body(INFO + f'("{line}").arg({bare});\n' + INFO + f'("{line}").arg({kept});\n'), [1])

    def test_a_line_that_tells_something_else(self):
        for line, given in (("Panel notice: %1", "noticeLevelName(level)"), ("Share failed: %1", "cls"),
                            ("Rows not read: %1", "rows.size()"), ("Rows not read: %1", "QString::number(rows)"),
                            ("Rows not read: %1", "file.errorString()"), ("Rows read: %1", "text"),
                            ("The import process ended: %1", "workerEndText(code, crashed)")):
            with self.subTest(line=line, given=given):
                self.assertEqual(self.body(INFO + f'("{line}").arg({given});\n'), [])
        self.assertEqual(self.body("  const int code = readAgain();\n" + INFO + '("Rows not read: %1").arg(code);\n'), [])

    def test_every_exception_is_still_there(self):
        """SAFE and FIXED name lines the application writes: one whose line has gone would hide a later one."""
        spec = importlib.util.spec_from_file_location("log_names", os.path.join(lctest.HERE, CHECK))
        check = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(check)
        listed = [*check.SAFE, *((name, words) for name, texts in check.FIXED.items() for words in texts)]
        sources = {}
        for name in {name for name, _ in listed}:
            with open(os.path.join(lctest.REPO, name), encoding="utf-8") as handle:
                sources[name] = handle.read()
        self.assertEqual([entry for entry in listed if entry[1] not in sources[entry[0]]], [])

    def test_words_given_later(self):
        # Names that do not say what they hold.
        for name, given in (("told", "  QString told;\n  told = modelText(e);\n"),
                            ("run->told", "  begin();\n  run->told = modelText(e);\n"),
                            ("m_told", "  begin();\n  m_told = errorText(e);\n")):
            with self.subTest(name=name):
                self.assertEqual(self.body(
                    INFO + f'("Before: %1").arg({name});\n' + given
                    + INFO + f'("Stopped: %1").arg({name});\n'
                    + INFO + f'("Stopped: %1").arg(logname::text({name}));\n'
                    # Asked about, not written.
                    + INFO + f'("Stopped: %1").arg({name}.isEmpty() ? 0 : 1);\n'
                    # Another function's.
                    + "}\n\nvoid Part::made() {\n" + INFO + f'("Made: %1").arg({name});\n'), [4])

    def test_a_variable_with_an_errors_words(self):
        for given in ("  const QString told = errorMessageOf(answer);\n",
                      '  const QString told = tr("Not started: %1").arg(errorText(e));\n'):
            with self.subTest(given=given):
                self.assertEqual(self.body(given + INFO + '("Refused: %1").arg(told);\n'), [2])
                self.assertEqual(self.body(given + INFO + '("Refused: %1").arg(logname::text(told));\n'), [])
        self.assertEqual(self.body('  const QString told = logname::text(errorText(e));\n' + INFO
                                   + '("Refused: %1").arg(told);\n'), [])

    def test_no_errors_words(self):
        for text in (INFO + '("Refused (%1)").arg(errorClassOf(answer));\n',
                     INFO + '("Refused%1").arg(errorText(e).isEmpty() ? QString() : QStringLiteral(" with words"));\n',
                     # Shown to the user, not logged.
                     '  showError(tr("Could not read it: %1").arg(errorText(e)));\n'):
            with self.subTest(text=text):
                self.assertEqual(self.body(text), [])

    def test_the_mark_to_use(self):
        self.write({SOURCE: HEAD + INFO + '("Not read: %1").arg(errorText(e));\n' + INFO
                    + '("Opened %1").arg(documentName());\n}\n'})
        _, lines = self.check(CHECK, "--all")
        words, name = self.findings(lines)
        self.assertIn("with logname::text ", words)
        self.assertIn("with logname::design, project or file ", name)

    def test_a_mark_that_would_be_written_out(self):
        self.assertEqual(self.body('  qInfo() << "Saved" << logname::file(name);\n'), [1])

    def test_no_finding(self):
        for text in (INFO + "(\"Design cue: '%1' %2\").arg(logname::design(designCueName()), dot);\n",
                     INFO + '("Files: %1").arg(logname::file(files).join(QStringLiteral(", ")));\n',
                     INFO + '("Files: %1").arg(files.size());\n',
                     # The words of a text or a comment, a flag, what is worked out from a design.
                     INFO + '("fileName() of %1").arg(count); // documentName()\n',
                     INFO + '("Show in %1").arg(design ? QStringLiteral("Root") : key);\n',
                     INFO + '("Features: %1").arg(featureCounts(design));\n',
                     # Not a log line.
                     "  showStatus(tr(\"Saved %1\").arg(QFileInfo(path).fileName()));\n"):
            with self.subTest(text=text):
                self.assertEqual(self.body(text), [])

    def test_only_the_applications_sources(self):
        text = HEAD + INFO + '("Opened %1").arg(documentName());\n}\n'
        self.assertEqual(self.places({"app/tests/part.cpp": text, "app/framework/TestDriverKeys.cpp": text,
                                      "tools/part/main.cpp": text}), [])

    def test_the_lines_a_branch_added(self):
        line = INFO + '("Opened %1").arg(documentName());\n'
        self.base({SOURCE: HEAD + line + "}\n"})
        self.assertEqual(self.places({}, "--base", "base"), [])
        self.commit({SOURCE: HEAD + line + "  update();\n" + line.replace("Opened", "Closed") + "}\n"})
        self.assertEqual(self.places({}, "--base", "base"), [SOURCE + ":5"])

    def test_every_log_line_of_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
