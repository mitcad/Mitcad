// SPDX-License-Identifier: MIT
#include "DesignPropertiesDialog.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QDateTime>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QPlainTextEdit>
#include <QTabWidget>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

DesignPropertiesDialog::DesignPropertiesDialog(Query query, const DesignTimes& session, bool editable, QWidget* parent)
    : QDialog(parent), m_query(std::move(query)), m_session(session) {
  setObjectName(QStringLiteral("designPropertiesDialog"));
  setWindowTitle(tr("Design Properties"));
  QJsonObject answer;
  try {
    answer = m_query({{QStringLiteral("query"), QStringLiteral("design_properties")}});
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Design Properties: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  m_summary = answer.value(QStringLiteral("summary")).toObject();
  const QJsonObject statistics = answer.value(QStringLiteral("statistics")).toObject();

  auto* layout = new QVBoxLayout(this);
  auto* tabs = new QTabWidget;
  layout->addWidget(tabs);

  // Summary: the root's property set Summary, also in Property Sets….
  auto* summaryPage = new QWidget;
  auto* summaryForm = new QFormLayout(summaryPage);
  const auto line = [this, editable](const char* key) {
    auto* edit = new QLineEdit(m_summary.value(QString::fromLatin1(key)).toString());
    edit->setObjectName(QStringLiteral("designProperties_%1").arg(QString::fromLatin1(key)));
    edit->setMinimumWidth(320);
    edit->setReadOnly(!editable);
    return edit;
  };
  // The root component's name, beside the title but no part of the set.
  const QJsonObject named = answer.value(QStringLiteral("component_name")).toObject();
  m_savedName = named.value(QStringLiteral("name")).toString();
  const QString formula = named.value(QStringLiteral("formula")).toString();
  const QString file = named.value(QStringLiteral("file_name")).toString();
  m_componentName = new QLineEdit(m_savedName);
  m_componentName->setObjectName(QStringLiteral("designProperties_componentName"));
  m_componentName->setMinimumWidth(320);
  m_componentName->setReadOnly(!editable || !formula.isEmpty());
  m_componentName->setPlaceholderText(file.isEmpty() ? tr("The file's name") : tr("%1 (the file's name)").arg(file));
  m_nameProblem = new QLabel;
  m_nameProblem->setObjectName(QStringLiteral("designProperties_nameProblem"));
  m_nameProblem->setWordWrap(true);
  setErrorStyleSheet(m_nameProblem);
  m_nameProblem->hide();
  auto* nameNote = new QLabel(
      formula.isEmpty()
          ? tr("What the assemblies that link this design call it. Leave it empty to use the file's name. The title is "
               "separate.")
          : tr("What the assemblies that link this design call it. It follows a formula: change it with Rename on the "
               "design's row in the Browser."));
  nameNote->setWordWrap(true);
  connect(m_componentName, &QLineEdit::textEdited, this, [this] { showNameProblem(QString()); });
  m_title = line("title");
  m_subject = line("subject");
  m_author = line("author");
  m_keywords = line("keywords");
  m_comments = new QPlainTextEdit(m_summary.value(QStringLiteral("comments")).toString());
  m_comments->setObjectName(QStringLiteral("designProperties_comments"));
  // Tab moves on, as in the fields above; Enter starts a new line.
  m_comments->setTabChangesFocus(true);
  m_comments->setMinimumHeight(90);
  m_comments->setReadOnly(!editable);
  summaryForm->addRow(tr("Component &name:"), m_componentName);
  summaryForm->addRow(QString(), m_nameProblem);
  summaryForm->addRow(QString(), nameNote);
  summaryForm->addRow(tr("&Title:"), m_title);
  summaryForm->addRow(tr("&Subject:"), m_subject);
  summaryForm->addRow(tr("&Author:"), m_author);
  summaryForm->addRow(tr("&Keywords:"), m_keywords);
  summaryForm->addRow(tr("&Comments:"), m_comments);
  auto* note = new QLabel(tr("The fields from the title on are kept with the design as the root component's property "
                             "set Summary; drawing title blocks show its title, author and comments."));
  note->setWordWrap(true);
  summaryForm->addRow(note);
  tabs->addTab(summaryPage, tr("Summary"));

  // Statistics: written by Save, read-only.
  auto* statisticsPage = new QWidget;
  auto* statisticsForm = new QFormLayout(statisticsPage);
  const auto value = [](const QString& text) {
    auto* label = new QLabel(text);
    label->setTextInteractionFlags(Qt::TextSelectableByMouse);
    return label;
  };
  const auto known = [&statistics](const char* key) {
    const QString text = statistics.value(QString::fromLatin1(key)).toString();
    return text.isEmpty() ? DesignPropertiesDialog::tr("unknown") : text;
  };
  m_created = value(timeText(statistics.value(QStringLiteral("created"))));
  m_lastSaved = value(timeText(statistics.value(QStringLiteral("last_saved"))));
  m_lastSavedBy = value(known("last_saved_by"));
  m_lastSavedWith = value(known("last_saved_with"));
  statisticsForm->addRow(tr("Created:"), m_created);
  statisticsForm->addRow(tr("Last saved:"), m_lastSaved);
  statisticsForm->addRow(tr("Last saved by:"), m_lastSavedBy);
  statisticsForm->addRow(tr("Last saved with:"), m_lastSavedWith);
  // The totals in the file hold a part of this session once it was saved.
  const QJsonObject counted = answer.value(QStringLiteral("session_counted")).toObject();
  const auto total = [&statistics, &counted](const char* key, qint64 now) {
    const QString name = QString::fromLatin1(key);
    return statistics.value(name).toInteger() + std::max<qint64>(now - counted.value(name).toInteger(), 0);
  };
  m_total = {total("open_seconds", session.openSeconds), total("active_seconds", session.activeSeconds)};
  const auto times = [&value](qint64 now, qint64 all) {
    return value(DesignPropertiesDialog::tr("%1 this session, %2 in total").arg(durationText(now), durationText(all)));
  };
  m_openTime = times(m_session.openSeconds, m_total.openSeconds);
  m_openTime->setObjectName(QStringLiteral("designProperties_openTime"));
  m_activeTime = times(m_session.activeSeconds, m_total.activeSeconds);
  m_activeTime->setObjectName(QStringLiteral("designProperties_activeTime"));
  statisticsForm->addRow(tr("Open time:"), m_openTime);
  statisticsForm->addRow(tr("Active time:"), m_activeTime);
  auto* timesNote = new QLabel(tr("Active time stops while you do nothing for the time set in Preferences › Files and "
                                  "Saving › Idle after. Save adds this session to the totals."));
  timesNote->setWordWrap(true);
  statisticsForm->addRow(timesNote);
  tabs->addTab(statisticsPage, tr("Statistics"));
  connect(tabs, &QTabWidget::currentChanged, this, [this, tabs, statisticsPage](int index) {
    const bool statisticsShown = tabs->widget(index) == statisticsPage;
    qDebug().noquote() << QStringLiteral("Design Properties tab: %1%2")
                              .arg(tabs->tabText(index),
                                   statisticsShown ? QStringLiteral(" (%1)").arg(statisticsText()) : QString());
  });

  // Not editable: nothing to apply, Close only (Esc too).
  const QDialogButtonBox::StandardButtons shown =
      editable ? QDialogButtonBox::StandardButtons(QDialogButtonBox::Ok | QDialogButtonBox::Cancel)
               : QDialogButtonBox::StandardButtons(QDialogButtonBox::Close);
  auto* buttons = new QDialogButtonBox(shown, this);
  connect(buttons, &QDialogButtonBox::accepted, this, &DesignPropertiesDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  m_title->setFocus();
}

void DesignPropertiesDialog::showNameProblem(const QString& problem) {
  m_nameProblem->setText(problem);
  m_nameProblem->setVisible(!problem.isEmpty());
  m_componentName->setAccessibleDescription(problem);
}

void DesignPropertiesDialog::accept() {
  const QString name = m_componentName->text().trimmed();
  if (!name.isEmpty() && name != m_savedName) {
    QJsonObject answer;
    try {
      answer = m_query({{QStringLiteral("query"), QStringLiteral("components")}});
    } catch (const std::exception& e) {
      // The command refuses a name that is taken as well.
      qWarning().noquote() << QStringLiteral("Design Properties: %1").arg(logname::text(QString::fromUtf8(e.what())));
    }
    const QJsonArray components = answer.value(QStringLiteral("components")).toArray();
    const bool taken = std::any_of(components.cbegin(), components.cend(), [&name](const QJsonValue& value) {
      const QJsonObject component = value.toObject();
      return component.value(QStringLiteral("uid")).toString() != QStringLiteral("C0") &&
             component.value(QStringLiteral("name")).toString() == name;
    });
    if (taken) {
      showNameProblem(tr("Another component of this design already has this name. Enter another one."));
      m_componentName->setFocus();
      m_componentName->selectAll();
      qDebug() << "Design Properties: the component name is taken";
      return;
    }
  }
  QDialog::accept();
}

QJsonObject DesignPropertiesDialog::changes() const {
  QJsonObject changed;
  if (const QString name = m_componentName->text().trimmed(); name != m_savedName) {
    changed.insert(QStringLiteral("component_name"), name);
  }
  const auto compare = [this, &changed](const char* key, const QString& text) {
    const QString name = QString::fromLatin1(key);
    if (text != m_summary.value(name).toString()) {
      changed.insert(name, text);
    }
  };
  compare("title", m_title->text());
  compare("subject", m_subject->text());
  compare("author", m_author->text());
  compare("keywords", m_keywords->text());
  compare("comments", m_comments->toPlainText());
  return changed;
}

QString DesignPropertiesDialog::statisticsText() const {
  return QStringLiteral("Created %1, Last saved %2, Last saved by %3, Last saved with %4")
      .arg(m_created->text(), m_lastSaved->text(), m_lastSavedBy->text(), m_lastSavedWith->text());
}

QString DesignPropertiesDialog::timesText() const {
  return QStringLiteral("open %1 s of %2 s, active %3 s of %4 s")
      .arg(m_session.openSeconds)
      .arg(m_total.openSeconds)
      .arg(m_session.activeSeconds)
      .arg(m_total.activeSeconds);
}

QString DesignPropertiesDialog::durationText(qint64 seconds) {
  const qint64 minutes = seconds / 60;
  if (minutes < 60) {
    return tr("%1 min").arg(minutes);
  }
  return tr("%1 h %2 min").arg(minutes / 60).arg(minutes % 60);
}

QString DesignPropertiesDialog::timeText(const QJsonValue& value) {
  const QDateTime time = QDateTime::fromString(value.toString(), Qt::ISODate);
  if (!time.isValid()) {
    return tr("unknown");
  }
  return QLocale().toString(time.toLocalTime(), QLocale::ShortFormat);
}

} // namespace mitcad
