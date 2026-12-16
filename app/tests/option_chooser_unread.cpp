// SPDX-License-Identifier: MIT
// An open table whose options cannot be read (mitcad#4462): with no rows to
// show instead (a part cut to length), the options' place says why in
// words, the query's error or refusal; with rows, the rows as before and
// no notice; with the options read, no notice.
#include "UnitTests.hpp"
#include "library/OptionChooser.hpp"

#include <cstdio>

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

void refusedTests() {
  // The query answers with no options and a refusal: the refusal shown.
  OptionChooser chooser;
  chooser.setOptionsQuery([](const QJsonObject&) {
    OptionsAnswer answer;
    answer.refused = QStringLiteral("the length is too long");
    return answer;
  });
  chooser.setTable(lengthTable());
  QLabel* notice = noticeOf(chooser);
  CHECK(notice != nullptr && !notice->isHidden());
  CHECK(notice != nullptr && notice->text().contains(QStringLiteral("the length is too long")));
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
  refusedTests();
  readTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(optionChooserUnreadTests);
