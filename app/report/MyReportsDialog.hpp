// SPDX-License-Identifier: MIT
#pragma once

// Help › My Reports (mitcad#1961): the reports the user sent to MitCad
// Cloud, newest first, each with who sees it, its issue's status ("Needs
// info", "Fixed in 0.64") and the replies of MitCad's team; Open in
// Browser shows the issue's page. A report the team replied to (or asked
// about) has a box to answer them (feedback_answer). Reports that wait to be sent are counted
// with Send Now. Not signed in: Sign In….
//
// Files for a report already sent (mitcad#7096): where the service takes
// them (its policy's `issue_files`), every report that takes answers has the
// box with Add Files… beside Send Answer, also when the team has not written
// yet. The files show as chips, always private; Send Answer then sends them
// with the text, which may be empty (feedback_add_files), with progress and
// Cancel. What was not sent stays in the dialog, per report, and sent again
// the upload goes on from where it stopped.
//
// The app as an identity (mitcad-cloud#36): the account's new notices (the
// team's replies, status changes) are listed above the reports, their rows
// in bold, and marked read; without an account, Open in MitCad Cloud opens
// the selected report (or the account's page) in the browser signed in,
// through the one-time web link, and a line says where the replies come.
//
// Logs for the UI tests: "My reports: shown, …", "My reports row: <title>;
// <status>; <who sees it>; <n> replies", "My reports row <title> at x,y",
// "My reports detail: <title>; …", "My reports notices: <n> new: …", "My
// reports: the service takes files", "My reports files: <n>", "My reports
// files sending: <n> files, <n> bytes", "My reports files sent", "My reports
// files not sent: <class>" (kinds, counts and sizes, never a name).

#include <functional>

#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QUrl>

class QLabel;
class QPlainTextEdit;
class QProgressBar;
class QPushButton;
class QTextBrowser;
class QTreeWidget;

namespace mitcad {
class RemoteTask;
}

namespace mitcad::report {

class MyReportsDialog : public QDialog {
  Q_OBJECT

public:
  struct Host {
    // The signed-in account's name; "" not signed in.
    QString account;
    // A MitCad Cloud command (the service added); `done` on the UI thread.
    std::function<void(const QJsonObject& command, std::function<void(const QJsonObject& answer)> done)> run;
    // The same for feedback_add_files, with the folder that keeps how far
    // it got: its progress and Cancel are the task's, which outlives the
    // dialog. None: files are not offered.
    std::function<RemoteTask*(const QJsonObject& command, std::function<void(const QJsonObject& answer)> done)> start;
    // A short message in the window's status bar.
    std::function<void(const QString&)> hint;
    // File › MitCad Cloud › Sign In….
    std::function<void()> signIn;
    // The reports waiting in the outbox, and sending them now.
    std::function<int()> waiting;
    std::function<void(std::function<void()> done)> sendWaiting;
    // Opens an address in the browser.
    std::function<void(const QUrl& url)> open;
    // The account is the app's own identity, and its kind ("installation",
    // "ordinary" once an e-mail address or GitHub was added).
    bool installation = false;
    QString kind;
    // "MitCad Cloud: <address>" when it is not the default.
    QString serviceNote;
    // The app's identity: opens a path on the site ("" the account's page)
    // signed in; none: Open in Browser.
    std::function<void(const QString& next, std::function<void(bool opened, const QString& error)> done)>
        openInCloud;
    // A report's page as a path on the service ("" not on it).
    std::function<QString(const QString& url)> pathOf;
  };

  MyReportsDialog(Host host, QWidget* parent);

private:
  void load();
  void showReports(const QJsonObject& answer);
  void showWaiting();
  void selected();
  void showDetail(const QJsonObject& report);
  void logRows() const;
  void sendAnswer();
  // Files added to the shown report (mitcad#7096).
  void loadPolicy();
  void showAnswerRow();
  void pickFiles();
  void showFiles();
  void updateSend();
  void sendFiles();
  void filesAnswered(const QString& report, const QJsonObject& answer);
  void setSending(bool sending);
  // The account's unread notices: listed, their rows marked, then read.
  void loadNotices();
  void showNotices(const QJsonObject& answer);
  void markNewRows();
  void openPage();

  Host m_host;
  QLabel* m_state = nullptr;
  QLabel* m_identity = nullptr;
  QLabel* m_notices = nullptr;
  QLabel* m_waiting = nullptr;
  QPushButton* m_sendNow = nullptr;
  QTreeWidget* m_list = nullptr;
  QTextBrowser* m_detail = nullptr;
  QPushButton* m_openPage = nullptr;
  QPushButton* m_refresh = nullptr;
  QWidget* m_answerRow = nullptr;
  QPlainTextEdit* m_answer = nullptr;
  QPushButton* m_sendAnswer = nullptr;
  QPushButton* m_addFiles = nullptr;
  QWidget* m_filesBox = nullptr;
  QLabel* m_filesNote = nullptr;
  QWidget* m_sendingRow = nullptr;
  QLabel* m_sendingText = nullptr;
  QProgressBar* m_sendingBar = nullptr;
  QPushButton* m_cancelSending = nullptr;
  QJsonObject m_policy; // the feedback policy; empty until it is read
  // What was written for a report and not sent, by its issue.
  struct Draft {
    QString text;
    QStringList files;
  };
  QHash<QString, Draft> m_drafts;
  QStringList m_files; // the shown report's
  bool m_sending = false;
  bool m_teamReplied = false; // to the shown report
  QJsonArray m_reports;
  QString m_shown;      // the report whose replies are shown
  QString m_shownIssue; // its issue
  QString m_shownTitle;
  QString m_shownStatus;
  QStringList m_newPages; // the pages of reports with new notices
};

} // namespace mitcad::report
