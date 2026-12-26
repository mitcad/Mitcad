#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""log-names.py on fixture sources and on this repository's own
(mitcad#6885)."""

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
                     INFO + '("%1 of %2").arg(logname::design(name), projectName);\n'):
            with self.subTest(text=text):
                self.assertEqual(self.body(text), [1])

    def test_a_variable_that_got_the_name_before(self):
        given = "  const QString name = QFileInfo(path).completeBaseName();\n"
        self.assertEqual(self.body(given + INFO + '("Imported %1").arg(name);\n'), [2])
        self.assertEqual(self.body(given + "  const QString name = tr(\"Part\");\n" + INFO + '("Made %1").arg(name);\n'), [])
        # Another function's variable of that name.
        self.assertEqual(self.body(given + "}\n\nvoid Part::made() {\n" + INFO + '("Made %1").arg(count);\n'), [])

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
