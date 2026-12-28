// SPDX-License-Identifier: MIT
// An open table whose options cannot be read (mitcad#4462): with no rows to
// show instead (a part cut to length), the options' place says why in
// words, the query's error; with rows, the rows as before and no notice;
// with the options read, no notice. A closed table shown again leaves one
// field of each name, the new one (mitcad#7159).
#include "UnitTests.hpp"
#include "library/OptionChooser.hpp"

#include <cstdio>

#include <QComboBox>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "option_chooser_unread.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A part cut to length's open table as library_show gives it: its length
// L an option, no rows.
QJsonObject lengthTable() {
  return QJsonObject{{QStringLiteral("options"), QJsonArray{QStringLiteral("L")}},
                     {QStringLiteral("closed"), false},
                     {QStringLiteral("rows"), QJsonArray()}};
}

QLabel* noticeOf(const OptionChooser& chooser) {
  return chooser.findChild<QLabel*>(QStringLiteral("partOptionsNotice"));
}

void failedQueryTests() {
  // The query fails: the reason where the options would be.
  OptionChooser chooser;
  chooser.setLogName(QStringLiteral("Test"));
  chooser.setOptionsQuery([](const QJsonObject&) {
    OptionsAnswer answer;
    answer.error = QStringLiteral("its design cannot be read");
    return answer;
  });
  chooser.setStockOption(QStringLiteral("L"), {QStringLiteral("1980 mm")});
  chooser.setTable(lengthTable());
  QLabel* notice = noticeOf(chooser);
  CHECK(notice != nullptr);
  if (notice == nullptr) {
    return;
  }
  CHECK(!chooser.isOpen());
  CHECK(!notice->isHidden());
  CHECK(notice->text().contains(QStringLiteral("cannot be read, so none are offered")));
  CHECK(notice->text().contains(QStringLiteral("its design cannot be read")));
  CHECK(chooser.parameters().isEmpty());

  // The same table with a row to choose: the rows instead, no notice.
  QJsonObject withRow = lengthTable();
  withRow.insert(QStringLiteral("default"), QStringLiteral("1980 mm"));
  withRow.insert(QStringLiteral("rows"),
                 QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("1980 mm")},
                                        {QStringLiteral("select"),
                                         QJsonObject{{QStringLiteral("L"), QStringLiteral("1980 mm")}}}}});
  chooser.setTable(withRow);
  CHECK(notice->isHidden());
}

void readTests() {
  // The options read: L offered, no notice.
  OptionChooser chooser;
  chooser.setOptionsQuery([](const QJsonObject&) {
    PartOption length;
    length.name = QStringLiteral("L");
    length.unit = QStringLiteral("mm");
    length.value = 1980.0;
    length.valueText = QStringLiteral("1980 mm");
    length.expression = QStringLiteral("1980 mm");
    OptionsAnswer answer;
    answer.options.append(length);
    return answer;
  });
  chooser.setTable(lengthTable());
  QLabel* notice = noticeOf(chooser);
  CHECK(chooser.isOpen());
  CHECK(notice != nullptr && notice->isHidden());
  CHECK(chooser.parameters().contains(QStringLiteral("L")));
}

void shownAgainTests() {
  // Closed rows set twice before the event loop runs, as Components in This
  // Design does before it opens: the first fields still exist, but only the
  // new one has the name.
  const auto row = [](const QString& name, const QString& length) {
    return QJsonObject{{QStringLiteral("name"), name},
                       {QStringLiteral("select"), QJsonObject{{QStringLiteral("Length"), length}}}};
  };
  const QJsonObject table{{QStringLiteral("options"), QJsonArray{QStringLiteral("Length")}},
                          {QStringLiteral("closed"), true},
                          {QStringLiteral("rows"),
                           QJsonArray{row(QStringLiteral("M10x20"), QStringLiteral("20")),
                                      row(QStringLiteral("M10x30"), QStringLiteral("30"))}}};
  OptionChooser chooser;
  chooser.setTable(table, QStringLiteral("M10x20"));
  chooser.setTable(table, QStringLiteral("M10x20"));
  CHECK(chooser.combos().size() == 1);
  const QList<QComboBox*> named = chooser.findChildren<QComboBox*>(QStringLiteral("librarySize0"));
  CHECK(named.size() == 1);
  CHECK(named == chooser.combos());
  if (named.size() != 1) {
    return;
  }
  CHECK(named.first()->currentText() == QStringLiteral("20"));
  CHECK(named.first()->findText(QStringLiteral("30")) == 1);
  named.first()->setCurrentIndex(1);
  CHECK(chooser.row() == QStringLiteral("M10x30"));
}

} // namespace

int optionChooserUnreadTests() {
  // The Supplier filter's preference read from a settings folder of the
  // test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("option_chooser_unread"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  failedQueryTests();
  readTests();
  shownAgainTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(optionChooserUnreadTests);
