// SPDX-License-Identifier: MIT
// Send Feedback's imported file (mitcad#4670): while the open design was
// made by an import, Attach offers "The imported file" beside "The design".
// An import with errors (it stopped early, a verdict or a notice that is an
// error) starts both on; one without errors leaves both off; a file no
// longer there is offered disabled with its reason; a design not made by
// an import has no such toggle. The preview offers the file checked and
// hands it to the delivery while it stays checked. On Qt's offscreen
// platform.
#include "UnitTests.hpp"
#include "report/ReportDialogs.hpp"
#include "report/ReportText.hpp"

#include <QAbstractButton>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QGroupBox>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QString>
#include <QTemporaryDir>
#include <QWidget>

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feedback_imported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace report = mitcad::report;

QAbstractButton* tile(QWidget* form, const char* name) {
  QCoreApplication::sendPostedEvents();
  return form->findChild<QAbstractButton*>(QString::fromLatin1(name));
}

QImage picture() {
  QImage image(320, 200, QImage::Format_ARGB32);
  image.fill(Qt::darkCyan);
  return image;
}

// A file the design came from, in `dir`.
QString writeSource(const QTemporaryDir& dir) {
  const QString path = QDir(dir.path()).filePath(QStringLiteral("bracket.step"));
  QFile file(path);
  if (file.open(QIODevice::WriteOnly)) {
    file.write("ISO-10303-21;\nEND-ISO-10303-21;\n");
  }
  return path;
}

// Which answers of an import count as errors.
void errorsOfAnImport() {
  CHECK(!report::importHadErrors(QJsonObject()));
  // Warnings alone are no errors.
  CHECK(!report::importHadErrors(QJsonObject{
      {QStringLiteral("verdict"), QJsonObject{{QStringLiteral("status"), QStringLiteral("warning")}}},
      {QStringLiteral("notices"), QJsonArray{QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")}}}}}));
  // The result's verdict (a row of its Import Report is an error).
  CHECK(report::importHadErrors(
      QJsonObject{{QStringLiteral("verdict"), QJsonObject{{QStringLiteral("status"), QStringLiteral("error")}}}}));
  // A notice at the level error.
  CHECK(report::importHadErrors(QJsonObject{
      {QStringLiteral("notices"), QJsonArray{QJsonObject{{QStringLiteral("level"), QStringLiteral("info")}},
                                             QJsonObject{{QStringLiteral("level"), QStringLiteral("error")}}}}}));
  // An .f3d file's design that stopped early, the rest as its bodies.
  CHECK(report::importHadErrors(QJsonObject{
      {QStringLiteral("report"),
       QJsonObject{{QStringLiteral("designs"),
                    QJsonArray{QJsonObject{{QStringLiteral("stopped"),
                                            QJsonObject{{QStringLiteral("item"), 12}}}}}}}}}));
  // Another import's report with an error verdict of its own.
  CHECK(report::importHadErrors(QJsonObject{
      {QStringLiteral("report"),
       QJsonObject{{QStringLiteral("verdict"), QJsonObject{{QStringLiteral("status"), QStringLiteral("error")}}}}}}));
  CHECK(!report::importHadErrors(QJsonObject{
      {QStringLiteral("report"),
       QJsonObject{{QStringLiteral("designs"),
                    QJsonArray{QJsonObject{{QStringLiteral("verdict"),
                                            QJsonObject{{QStringLiteral("status"), QStringLiteral("ok")}}}}}}}}}));
  CHECK(report::importedFileZipName(QStringLiteral("/work/models/bracket.step")) ==
        QLatin1String("mitcad-report/imported/bracket.step"));
}

// A design not made by an import: no toggle.
void notImported() {
  report::FeedbackDialog dialog(picture(), true, [](const report::Feedback&) { return false; }, nullptr);
  dialog.setImportedFile(report::ImportedFile());
  dialog.show();
  QAbstractButton* imported = tile(&dialog, "feedbackImported");
  CHECK(imported != nullptr && imported->isHidden());
  CHECK(!dialog.feedback().includeImported);
  CHECK(!dialog.feedback().includeDesign);
}

// An import without errors: the toggle shown, both off; on when clicked.
void importedWithoutErrors(const QString& source) {
  report::FeedbackDialog dialog(picture(), true, [](const report::Feedback&) { return false; }, nullptr);
  dialog.setImportedFile(report::ImportedFile{source, false});
  dialog.show();
  QAbstractButton* imported = tile(&dialog, "feedbackImported");
  CHECK(imported != nullptr && !imported->isHidden() && imported->isEnabled());
  CHECK(imported != nullptr && !imported->isChecked());
  CHECK(imported != nullptr &&
        QString(imported->text()).remove(QLatin1Char('&')) == QLatin1String("The imported file"));
  CHECK(!dialog.feedback().includeImported);
  CHECK(!dialog.feedback().includeDesign);
  if (imported != nullptr) {
    imported->click();
  }
  CHECK(dialog.feedback().includeImported);
  CHECK(!dialog.feedback().includeDesign);
}

// An import with errors: the design and the imported file start on; the
// user can turn either off.
void importedWithErrors(const QString& source) {
  report::FeedbackDialog dialog(picture(), true, [](const report::Feedback&) { return false; }, nullptr);
  dialog.setImportedFile(report::ImportedFile{source, true});
  dialog.show();
  QAbstractButton* imported = tile(&dialog, "feedbackImported");
  QAbstractButton* design = tile(&dialog, "feedbackDesign");
  CHECK(imported != nullptr && imported->isChecked());
  CHECK(design != nullptr && design->isChecked());
  CHECK(dialog.feedback().includeImported && dialog.feedback().includeDesign);
  if (imported != nullptr) {
    imported->click();
  }
  CHECK(!dialog.feedback().includeImported);
  CHECK(dialog.feedback().includeDesign);
}

// The file moved or deleted since: the toggle disabled, its tooltip saying
// why; the report goes without it.
void importedFileGone(const QTemporaryDir& dir) {
  const QString gone = QDir(dir.path()).filePath(QStringLiteral("moved-away.f3d"));
  report::FeedbackDialog dialog(picture(), true, [](const report::Feedback&) { return false; }, nullptr);
  dialog.setImportedFile(report::ImportedFile{gone, true});
  dialog.show();
  QAbstractButton* imported = tile(&dialog, "feedbackImported");
  CHECK(imported != nullptr && !imported->isHidden() && !imported->isEnabled());
  CHECK(imported != nullptr && !imported->isChecked());
  CHECK(imported != nullptr && imported->toolTip().contains(QStringLiteral("no longer")));
  CHECK(!dialog.feedback().includeImported);
  // The design still starts on for a broken import.
  CHECK(dialog.feedback().includeDesign);
}

// The preview: the file offered checked, handed on while it stays so.
void previewOffersIt(const QString& source, const QTemporaryDir& dir) {
  report::Report sent;
  sent.title = QStringLiteral("Bug: Import broke the fillet");
  {
    report::ReportPreviewDialog preview(sent, QImage(), QStringLiteral("tracker.test"), nullptr, QString(),
                                        report::DesignZip(), QStringList(), report::CloudPreview(), source);
    auto* box = preview.findChild<QGroupBox*>(QStringLiteral("reportSection_imported"));
    CHECK(box != nullptr && box->isChecked() && box->isEnabled());
    CHECK(preview.importedFile() == source);
    if (box != nullptr) {
      box->setChecked(false);
    }
    CHECK(preview.importedFile().isEmpty());
  }
  {
    // To MitCad Cloud: private always, without a choice.
    report::CloudPreview cloud;
    cloud.account = QStringLiteral("Ada Example");
    report::ReportPreviewDialog preview(sent, QImage(), QStringLiteral("cloud.test"), nullptr, QString(),
                                        report::DesignZip(), QStringList(), cloud, source);
    CHECK(preview.importedFile() == source);
    CHECK(preview.findChild<QWidget*>(QStringLiteral("reportVisibility_imported")) != nullptr);
    CHECK(!preview.groupPublic(QStringLiteral("design")));
  }
  {
    // Gone since the form: not offered.
    const QString gone = QDir(dir.path()).filePath(QStringLiteral("moved-away.f3d"));
    report::ReportPreviewDialog preview(sent, QImage(), QStringLiteral("tracker.test"), nullptr, QString(),
                                        report::DesignZip(), QStringList(), report::CloudPreview(), gone);
    auto* box = preview.findChild<QGroupBox*>(QStringLiteral("reportSection_imported"));
    CHECK(box != nullptr && !box->isEnabled());
    CHECK(preview.importedFile().isEmpty());
  }
  {
    // Not asked for: no section.
    report::ReportPreviewDialog preview(sent, QImage(), QStringLiteral("tracker.test"), nullptr);
    CHECK(preview.findChild<QGroupBox*>(QStringLiteral("reportSection_imported")) == nullptr);
    CHECK(preview.importedFile().isEmpty());
  }
}

// The public response's limit controls the preview for design, imported
// file and screenshot. On a failed read, all three fit the default.
void previewWithoutAnAccountUsesThePolicyLimit(const QString& source) {
  const auto checkPreview = [&](const QJsonObject& answer, qint64 expectedLimit, bool tooLarge) {
    report::CloudPreview cloud;
    cloud.withoutAccount = true;
    cloud.applyPolicyLimit(answer.value(QStringLiteral("policy")).toObject());
    CHECK(cloud.maxBytes == expectedLimit);
    const report::Report sent;
    const report::DesignZip design{QStringLiteral("design.zip"), 100, QString()};
    report::ReportPreviewDialog preview(sent, picture(), QStringLiteral("cloud.test"), nullptr, QString(),
                                        design, QStringList(), cloud, source);
    const auto* designNote = preview.findChild<QLabel*>(QStringLiteral("reportDesignNote"));
    CHECK(designNote != nullptr && designNote->text().contains(QStringLiteral("larger than")) == tooLarge);
    const auto* importedNote = preview.findChild<QLabel*>(QStringLiteral("reportImportedNote"));
    CHECK(importedNote != nullptr && importedNote->text().contains(QStringLiteral("larger than")) == tooLarge);
    CHECK((preview.findChild<QLabel*>(QStringLiteral("reportScreenshotTooLarge")) != nullptr) == tooLarge);
  };
  checkPreview(QJsonObject{{QStringLiteral("policy"), QJsonObject{{QStringLiteral("max_report_bytes"), 16}}}}, 16,
               true);
  checkPreview(QJsonObject{{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("network")}}}},
               209715200, false);
}

} // namespace

int feedbackImportedTests() {
  failures = 0;
  errorsOfAnImport();
  QTemporaryDir dir;
  CHECK(dir.isValid());
  const QString source = writeSource(dir);
  CHECK(QFile::exists(source));
  notImported();
  importedWithoutErrors(source);
  importedWithErrors(source);
  importedFileGone(dir);
  previewOffersIt(source, dir);
  previewWithoutAnAccountUsesThePolicyLimit(source);
  return failures;
}

MITCAD_UNIT_TEST(feedbackImportedTests);
