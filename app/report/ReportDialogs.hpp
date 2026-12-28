// SPDX-License-Identifier: MIT
#pragma once

// The dialogs of feedback and error reports (mitcad#61, mitcad#62):
// Help > Send Feedback's form and the preview every report goes through
// before anything is sent (ReportCenter.hpp).

#include <functional>

#include <QAbstractButton>
#include <QByteArray>
#include <QDialog>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QMap>
#include <QPair>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QUrl>
#include <QWidget>

#include "report/FeedbackRefine.hpp"
#include "report/ReportText.hpp"

class QButtonGroup;
class QPushButton;
class QComboBox;
class QGroupBox;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QScrollArea;
class QShowEvent;
class QTimer;
class QVBoxLayout;

namespace mitcad {
class BusyMark; // framework/BusyMark.hpp
}

namespace mitcad::report {

// A screenshot the user can crop: a drag selects the part to keep, Reset
// takes the whole again.
class ScreenshotView : public QWidget {
  Q_OBJECT

public:
  explicit ScreenshotView(QWidget* parent = nullptr);

  void setImage(const QImage& image);
  // The image as cropped (the whole one without a crop).
  QImage image() const;
  const QImage& sourceImage() const { return m_image; }
  QRect cropRect() const { return m_crop; }
  void setCropRect(const QRect& crop);
  void reset();
  // Logs where the image is, for UI tests ("<name> image at x,y w h").
  void logPlace(const QString& name) const;

signals:
  void cropped();

protected:
  void paintEvent(QPaintEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  QSize sizeHint() const override;

private:
  QRect shownRect() const;  // where the image is drawn
  QPoint toImage(const QPoint& point) const;

  QImage m_image;
  QRect m_crop; // in image pixels; null: the whole image
  QPoint m_from;
  QPoint m_to;
  bool m_dragging = false;
};

// What Help > Send Feedback's form gathered.
struct Feedback {
  QString kind; // "bug", "tweak", "feature" (mitcad#2563), "question" (mitcad#2725)
  QString summary;
  QString description;
  QString contact;
  bool diagnostics = true;
  QImage screenshot; // null when left out
  // Include the design (mitcad#1795): a zip of the open design and the
  // files it refers to, the report, the screenshot and the log.
  bool includeDesign = false;
  // The imported file (mitcad#4670): the file the open design was
  // imported from, byte for byte.
  bool includeImported = false;
  // Include the logs (mitcad#1896): this session's and the previous
  // session's log files.
  bool includeLogs = false;
  // Files the user added (MitCad Cloud only, mitcad#1961).
  QStringList files;
  // Refine with AI filled the form (mitcad#2626): the diagnostics say the
  // report was pre-triaged by an AI agent.
  bool aiRefined = false;
  // The screenshot is for the developers only (Send Feedback on a Region,
  // mitcad#2616): a delivery that can keep a part private keeps it so,
  // unless the organization's setting says otherwise.
  bool screenshotPrivate = false;
};

// How the form starts: as Help › Send Feedback (the window's screenshot,
// off), or with a region the user dragged over (Send Feedback on a Region,
// mitcad#2616: the kind Bug, the region's screenshot on and private, the
// crop's reset back to the region, the description with the keyboard).
enum class FeedbackStart { Window, Region };

// Refine with AI for a tweak or a feature (mitcad#2626, FeedbackRefine.hpp): the chat's
// agent, which the form asks; none: no button.
struct FeedbackAi {
  // The chat's agent takes a message now (ChatController::ready).
  std::function<bool()> ready;
  // The agent looked for, once, when the kind is first Tweak or Feature (as
  // the chat panel does when it first opens); its answer comes as
  // aiStateChanged.
  std::function<void()> lookFor;
  // Pressed: the chat shown with the message (its line, the agent's
  // context) and the form's screenshot as a PNG ("" none).
  std::function<void(const QString& text, const QString& context, const QByteArray& screenshot)> ask;
  // The open design's name, for the agent ("" none).
  QString design;
};

// Each of `files` as a chip in `box` (its layout a QGridLayout): its name
// and a small × that calls `remove` with it. Send Feedback's added files and
// My Reports' (mitcad#7096).
void showFileChips(QWidget* box, const QStringList& files, const std::function<void(const QString& file)>& remove);

// Help › Send Feedback with MitCad Cloud (mitcad#1961): signed in, the form
// sends to the service (Add Files…, similar reports with Me Too); signed
// out, it offers Sign In… and Send Without an Account (mitcad-cloud#36)
// beside the public tracker path. While MitCad Cloud is off (mitcad#2322)
// Sign In… and Send Without an Account are the one-time connection that
// turns it on and accepts its terms. While off, opening the form reads
// the public report limit.
struct FeedbackCloud {
  // MitCad Cloud is available here (mitcad#2988, cloudAvailable()): false,
  // the strip names the public issue list only and offers nothing of it.
  bool available = true;
  // MitCad Cloud is off: Sign In… and Send Without an Account turn it on;
  // the strip says so, with the terms.
  bool turnsOn = false;
  // The service's Terms of Service, linked in that line ("" none).
  QString termsUrl;
  // Help › My Reports (none: no link in the strip).
  std::function<void()> myReports;
  // The signed-in account's name; "" not signed in (the tracker's path).
  QString account;
  // Not signed in: File › MitCad Cloud › Sign In… (none: no offer).
  std::function<void()> signIn;
  // Not signed in: Send Without an Account (none: no offer). Chosen, the
  // form goes to MitCad Cloud as with an account; nothing reaches the
  // service before Send.
  std::function<void()> withoutAccount;
  // Send Without an Account was chosen in the open form (mitcad#3295): with
  // no account signed in the report still goes without one
  // (FeedbackDialog::setCloud).
  bool withoutAccountChosen = false;
  // Opens a link of the strip (the Terms of Service) in the browser.
  std::function<void(const QUrl& url)> openLink;
  // Signed in: the issues like a title (public ones and the user's
  // organisation's), `done` with the service's cards (id, title, votes,
  // can_vote, vote_blocked, votes_needed) on the UI thread.
  std::function<void(const QString& query, std::function<void(const QJsonArray& items)> done)> similar;
  // Me Too on an issue; `done(true)` when it was taken.
  std::function<void(const QString& issueId, std::function<void(bool ok)> done)> meToo;
  // Signed in: the report kinds open to the user now (mitcad#2725, the
  // reporting limits of mitcad-cloud#84), `done` on the UI thread with
  // each of the service's kinds and whether it is open ({"bug": true,
  // "wish": false, ...}: a wish is the form's Tweak and Feature, cloudKind;
  // empty when not known: every kind open). None: not asked.
  std::function<void(std::function<void(const QJsonObject& open)> done)> reportKinds;
};

// A choice shown as a tile (docs/ui-conventions.md, "Icon tiles"): an
// icon, a name and a dim line under it; checked, the accent's outline (a
// kind also the faint hover fill), never a filled accent. A kind's tile
// (Send Feedback's Bug, Tweak, Feature, Question) stands in an exclusive
// QButtonGroup, whose arrow keys move the choice; a toggle's tile
// (Attach's Diagnostics…) shows a check mark while it is on. The name may
// carry a mnemonic (&Tweak).
class ChoiceTile : public QAbstractButton {
  Q_OBJECT

public:
  enum class Kind { Choice, Toggle };

  ChoiceTile(Kind kind, const QString& iconName, const QString& name, const QString& line, QWidget* parent = nullptr);

  void setLine(const QString& line);
  QString line() const { return m_line; }
  // A kind's tile in one row: the icon beside the name, no line (the form
  // to MitCad Cloud, which has more to show).
  void setCompact(bool compact);

  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;
  bool hasHeightForWidth() const override { return true; }
  int heightForWidth(int width) const override;

protected:
  void paintEvent(QPaintEvent* event) override;
  bool event(QEvent* event) override;

private:
  int iconSize() const;
  // The room of the texts beside or under the icon in a tile `width` wide.
  int textWidth(int width) const;
  QFont nameFont() const;
  QFont lineFont() const;
  // The line as shown: none in a compact tile.
  QString shownLine() const { return m_compact ? QString() : m_line; }

  Kind m_kind;
  QString m_icon;
  QString m_line;
  bool m_compact = false;
};

// Help > Send Feedback (mitcad#2322's look): a header, the kind as four
// tiles (Bug, Tweak and Feature, mitcad#2563, and MitCad Cloud's Question,
// mitcad#2725), a summary, a description whose label follows the kind, an
// optional contact address, Attach's toggles (diagnostics on; a screenshot
// of the window, croppable, or with FeedbackStart::Region the region's, on;
// the design, offered while a design is open, mitcad#1795; the logs,
// mitcad#1896; the imported file, mitcad#4670) and one strip that says where the report goes (the public
// issue list, or MitCad Cloud). Preview builds the report and shows
// ReportPreviewDialog; the form closes when that sends. With the kind Tweak
// or Feature and the chat's agent ready, Refine with AI beside the
// description (mitcad#2626) asks the chat, whose agent fills the form
// through refine(); the form is shown without blocking the window, so that
// the chat takes input beside it (ReportCenter::sendFeedback).
class FeedbackDialog : public QDialog {
  Q_OBJECT

public:
  // `preview` shows the report's preview for what the form holds and
  // returns whether it was sent; `designOpen` offers Include the design.
  // `start`: Region for Send Feedback on a Region (see FeedbackStart).
  FeedbackDialog(const QImage& screenshot, bool designOpen, std::function<bool(const Feedback&)> preview,
                 QWidget* parent, FeedbackCloud cloud = FeedbackCloud(),
                 FeedbackStart start = FeedbackStart::Window);

  Feedback feedback() const;

  // The route changed while the form is open (mitcad#3295: a sign-in from
  // its Sign In… or elsewhere, finished or not, a sign-out): the strip,
  // the account it names and what depends on the account (the title, the
  // texts of who sees what, the kinds open to the account, Add Files…, the
  // similar reports) follow `cloud`, in place. The draft stays as the user
  // left it: the kind, the summary, the description, the contact, Attach's
  // toggles, the screenshot and its crop (a region's too) and the files
  // added (sent only to MitCad Cloud). Logs "Feedback: the form keeps its
  // draft: <route before> -> <route now>" when the route changed.
  void setCloud(FeedbackCloud cloud);
  // Where the report goes now, for the log and tests: "the public issue
  // list", "MitCad Cloud without an account", "MitCad Cloud as <account>".
  QString routeWords() const;
  // Files added to the report (Add Files… picks them); sent with it to
  // MitCad Cloud only.
  void addFiles(const QStringList& files);

  // Refine with AI (mitcad#2626): the chat's agent, and its state changed
  // (the button follows it).
  void setAi(FeedbackAi ai);
  void aiStateChanged();
  // feedback_refine's fill of the summary and the description; `error`
  // in words when it is refused, which fills nothing.
  QJsonObject refine(const QJsonObject& arguments, QString* error);

  // The screenshot shown and attached, its crop undone (mitcad#3961: a
  // region picked again). `empty`: the picture shows nothing; Screenshot
  // is off, and a region's form says the screenshot came out empty with
  // Try Again (regionAgain). Logs "Feedback screenshot came out empty"
  // or "Feedback screenshot WxH".
  void setScreenshot(const QImage& screenshot, bool empty);

  // A picture on the clipboard (a screenshot of the system's tool, an image
  // copied elsewhere; mitcad#4354) as the report's screenshot, in place of
  // the window's or the region's: Screenshot on, its crop undone, Whole
  // Picture undoing a crop of it. Paste Image and the Paste key (outside a
  // text field) call it; `how` says which, for the log ("the button", "the
  // key"). Logs "Feedback: picture pasted from the clipboard (WxH, <how>)",
  // or "Feedback: no picture on the clipboard to paste (<how>)" and keeps the
  // screenshot as it was.
  void pasteImage(const QString& how);

  // The file the open design was imported from (mitcad#4670), before the
  // form shows: Attach then has "The imported file" beside "The design",
  // private to MitCad's team as the design. When that import had errors,
  // both start on (a report of a broken import needs them), else both
  // off. A file no longer there (moved, deleted): the toggle disabled, its
  // tooltip saying so. No path: no toggle. Logs "Feedback imported file:
  // .<suffix> file, <on|off|not there>[, the import had errors], design
  // <on|off>" (the file's kind, never its name).
  //
  // An assembly whose import read other files too (mitcad#7096): to MitCad
  // Cloud the toggle is "The imported files" and says how many there are
  // and their size together ("667 files, 233 MB"); to the issue list it is
  // the one file. Logs "Feedback imported files: <n> files, <n> bytes, <n>
  // left out".
  void setImportedFile(const ImportedFile& imported);

  // Every way the form closes (Cancel, Escape, its title bar, sent) comes
  // here; one while its preview is under way is noted (see preview()).
  void done(int result) override;

  // The form waits for MitCad Cloud (mitcad#7148; ReportCenter::cloudPolicy
  // says when it begins and ends): "Waiting for MitCad Cloud…" with the busy
  // mark beside Preview… and Cancel, once the wait has lasted a moment
  // (BusyMark), in room the row keeps, so that no button moves. Logs "Send
  // Feedback: waiting text shown after N ms: <text>" and "Send Feedback:
  // waiting text hidden after N ms".
  void setWaiting(bool on);

signals:
  // Try Again on an empty region screenshot: pick the region again, the
  // form's draft kept (ReportCenter hides the form meanwhile).
  void regionAgain();

protected:
  // The frame is known once shown: the form fitted to the screen again,
  // and kept on it (mitcad#3968).
  void showEvent(QShowEvent* event) override;

private:
  // The form as tall as its contents at its width (their minimum, as
  // before mitcad#3968), at most the screen's available area beside the
  // window frame: then the body scrolls and Preview… and Cancel stay in
  // sight below it, the dialog moved up into the screen where it grew past
  // it. Logs "Send Feedback: the form scrolls to fit the screen" and
  // "Send Feedback: the whole form fits the screen" when that changes.
  void fitForm();
  // Preview…: `preview` with what the form holds, one at a time
  // (mitcad#7095). It waits in event loops of its own (MitCad Cloud's
  // policy, the dialogs up to Report Sent, which are the form's children)
  // while the form, not modal, takes input: until it returns, Preview… is
  // disabled, its tooltip saying why (mitcad#7148), and another press does
  // nothing, and the form is not deleted.
  // Closed meanwhile, the form is hidden at once and deleted then.
  void preview();
  // The kind chosen: the description's label and placeholder follow it.
  void kindChosen(const QString& kind);
  QString kind() const;
  // Refine with AI shown while the kind is Tweak or Feature and the agent
  // is ready.
  void updateRefine();
  void refineWithAi();
  // A field edited: the note after a fill goes with the user's first edit.
  void fieldChanged();
  // MitCad Cloud: the form's texts, Add Files… and the similar reports;
  // `account` "" without an account.
  void setUpCloud(const QString& account);
  // The public issue list (signed out, mitcad#3295): the form's texts as
  // they are without MitCad Cloud; the files added stay in the draft.
  void setUpTracker();
  // The texts that follow the route: the window's title, the subtitle, the
  // contact's, the kinds' and Attach's lines and tooltips.
  void showAudience();
  // The strip above the buttons, for where the report goes now.
  void showRoute();
  // MitCad Cloud: Add Files…, and the similar reports of the summary.
  void pickFiles();
  void showFiles();
  void findSimilar();
  void showSimilar(const QJsonArray& items);
  // MitCad Cloud's report kinds (mitcad#2725): a kind not open to the user
  // disabled with its reason, the choice moved off it.
  void showKinds(const QJsonObject& open);

  std::function<bool(const Feedback&)> m_preview;
  FeedbackStart m_start = FeedbackStart::Window;
  QLabel* m_subtitle = nullptr;
  bool m_designOpen = false;
  QButtonGroup* m_kinds = nullptr;
  QList<ChoiceTile*> m_kindTiles;
  QLineEdit* m_summary = nullptr;
  QLabel* m_descriptionLabel = nullptr;
  QPlainTextEdit* m_description = nullptr;
  QLineEdit* m_contact = nullptr;
  ChoiceTile* m_diagnostics = nullptr;
  ChoiceTile* m_screenshot = nullptr;
  ChoiceTile* m_design = nullptr;
  ChoiceTile* m_logs = nullptr;
  // The imported file (mitcad#4670), shown with setImportedFile.
  ChoiceTile* m_imported = nullptr;
  ImportedFile m_importedFile;
  ImportedFilesNow m_importedNow;
  bool m_importedThere = false;
  ScreenshotView* m_view = nullptr;
  QWidget* m_viewRow = nullptr;
  // The empty screenshot's warning and Try Again (mitcad#3961).
  QWidget* m_emptyRow = nullptr;
  FeedbackCloud m_cloud;
  // To MitCad Cloud (signed in, or Send Without an Account chosen).
  bool m_toCloud = false;
  QString m_whom; // the account; "" without one
  QWidget* m_route = nullptr;
  QStringList m_files;
  QWidget* m_filesRow = nullptr;
  QWidget* m_filesBox = nullptr;
  QWidget* m_similar = nullptr;
  QVBoxLayout* m_similarLayout = nullptr;
  QTimer* m_similarTimer = nullptr;
  QString m_similarAsked;
  // The similar reports shown, for Refine with AI: title and votes.
  QList<QPair<QString, int>> m_similarShown;
  // Refine with AI (mitcad#2626).
  FeedbackAi m_ai;
  QPushButton* m_refine = nullptr;
  QLabel* m_refineNote = nullptr;
  feedback_refine::Note m_note;
  bool m_aiRefined = false;
  bool m_aiLookedFor = false;
  // The account whose report kinds were asked (mitcad#2725), asked again
  // for another account (mitcad#3295).
  QString m_kindsAccount;
  // Everything above the buttons, in a scroll area (mitcad#3968), and the
  // buttons' row below it; whether the body scrolls now.
  QScrollArea* m_scroll = nullptr;
  QWidget* m_body = nullptr;
  QWidget* m_buttonRow = nullptr;
  bool m_scrolls = false;
  // Preview…, whether its preview is under way, and whether the form has
  // closed since that began (mitcad#7095).
  QPushButton* m_previewButton = nullptr;
  bool m_previewing = false;
  bool m_closedInPreview = false;
  // The wait for MitCad Cloud (setWaiting): the mark and its words.
  BusyMark* m_waiting = nullptr;
  QLabel* m_waitingText = nullptr;
  // Paste Image (mitcad#4354): Add Files… beside it (MitCad Cloud only),
  // Whole Window (Region, Picture) under the crop view, and whether the
  // screenshot is a pasted picture.
  QPushButton* m_addFiles = nullptr;
  QPushButton* m_paste = nullptr;
  QPushButton* m_reset = nullptr;
  bool m_pasted = false;
  // Paste Image enabled while the clipboard holds a picture, its tooltip
  // saying why not otherwise.
  void updatePaste();
};

// The preview's MitCad Cloud part (mitcad#1961): who sees each part. With
// an account the preview offers Who Sees It for every section, by its
// group: "text", "diagnostics", "screenshot", "logs", "design", "files"
// (the section's text groups by report::visibilityGroup).
struct CloudPreview {
  QString account;      // "" : the public tracker's path, no choices
  // Send without an account (mitcad-cloud#36): to MitCad Cloud with the
  // choices, `account` "" until the first send registers this computer.
  bool withoutAccount = false;
  // "MitCad Cloud: <address>" when it is not the default ("" else).
  QString serviceNote;
  QString organisation; // the organisation whose policy holds ("" none)
  bool forcedPrivate = false;
  // The preselection by group: true public.
  QMap<QString, bool> publicByDefault;
  // A report's limit from the policy, with MitCad Cloud's 512 MiB default.
  qint64 maxBytes = 512LL * 1024 * 1024;
  void applyPolicyLimit(const QJsonObject& policy) {
    const qint64 limit = policy.value(QStringLiteral("max_report_bytes")).toInteger();
    if (limit > 0) {
      maxBytes = limit;
    }
  }
  QStringList files; // the files the user added
  // The imported assembly with the other files its import read
  // (mitcad#7096), one zip made when the report is sent; no `files` of its
  // own for an import of one file.
  ImportedFile imported;
};

// The preview of a report: everything it contains, masked, as editable
// sections that can be left out, the title, the duplicate key, and where
// Send takes it. Nothing is sent from here: Send accepts the dialog, and
// ReportCenter delivers what report() then returns.
class ReportPreviewDialog : public QDialog {
  Q_OBJECT

public:
  // `logFile`: the latest debug log (mitcad#269), offered unchecked; "" none.
  // `design`: the design's zip (mitcad#1795), its path "" when the form did
  // not ask for it; offered checked, with its size.
  // `sessionLogs`: the session logs the form asked for (mitcad#1896),
  // offered checked; in the design's zip when there is one.
  // `cloud`: with an account, Send uploads to MitCad Cloud and every part
  // has its Who Sees It (mitcad#1961).
  // `importedFile`: the file the open design was imported from
  // (mitcad#4670) when the form asked for it, offered checked with its
  // size; private always, as the design. To MitCad Cloud it goes as an
  // attachment of its own; else into the design's zip, or beside it.
  ReportPreviewDialog(const Report& report, const QImage& screenshot, const QString& destination, QWidget* parent,
                      const QString& logFile = QString(), const DesignZip& design = DesignZip(),
                      const QStringList& sessionLogs = QStringList(), const CloudPreview& cloud = CloudPreview(),
                      const QString& importedFile = QString());

  // The report as edited, with the sections left out unchecked.
  Report report() const;
  // The screenshot when it is still included, else a null image.
  QImage screenshot() const;
  // The debug log's file when the user checked it, else "".
  QString logFile() const;
  // Whether the design's zip is still included (made, and checked).
  bool designIncluded() const;
  // The session logs when they are still included, else none.
  QStringList sessionLogs() const;
  // The imported file when it is still included (mitcad#4670), else "".
  QString importedFile() const;
  // MitCad Cloud: whether a group's parts are public (always false under
  // a forced policy), and the added files still included.
  bool groupPublic(const QString& group) const;
  QStringList addedFiles() const;

  // Who sees a private part, in the words of its Who Sees It: "Private: you
  // and MitCad's developers", or with the organisation.
  static QString privateText(const QString& organisation);

protected:
  void showEvent(QShowEvent* event) override;

private:
  void logContent() const;
  // Whether Send takes the report to MitCad Cloud (an account, or without
  // one), not to the issue form.
  bool cloudRoute() const;
  // The largest file the route in use takes (mitcad#5115): MitCad Cloud's
  // limit (`CloudPreview::maxBytes`, as the service reports it) to MitCad
  // Cloud, the issue's attachmentLimit() (25 MB) on the e-mail route.
  qint64 sizeLimit() const;
  // MitCad Cloud: the Who Sees It menu of a group in a section's box.
  void addVisibility(QGroupBox* box, const QString& group);
  void setGroupPublic(const QString& group, bool on);

  Report m_report;
  QImage m_screenshot;
  QLineEdit* m_title = nullptr;
  QList<QGroupBox*> m_boxes;
  QList<QPlainTextEdit*> m_texts;
  QGroupBox* m_screenshotBox = nullptr;
  QString m_logFile;
  QGroupBox* m_logFileBox = nullptr;
  DesignZip m_design;
  QGroupBox* m_designBox = nullptr;
  QStringList m_sessionLogs;
  QGroupBox* m_sessionLogsBox = nullptr;
  QString m_importedFile;
  QGroupBox* m_importedBox = nullptr;
  CloudPreview m_cloud;
  QGroupBox* m_filesBox = nullptr;
  QMap<QString, bool> m_public; // group → public
  QList<QPair<QString, QComboBox*>> m_visibility;
};

// Logs "<what> at x,y" for UI tests, in the main window's coordinates (the
// centre of `rect` in `widget`'s).
void logPlace(const QString& what, const QWidget* widget, const QRect& rect);

} // namespace mitcad::report
