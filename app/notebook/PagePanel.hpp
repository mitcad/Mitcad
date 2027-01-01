// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "PageText.hpp"

class QHBoxLayout;
class QLabel;
class QPushButton;
class QToolButton;

namespace mitcad {

// A page of the Notebook beside the view (mitcad#8137): its name and where
// it is, a small toolbar for those who do not know Markdown, the page
// (PageText) and what a click in the view offers to link to. The model can
// be worked on while it is open. MainWindowNotebook.cpp gives it the design.
//
// One stretch of writing is one undo step: the page is saved when the
// keyboard leaves it, before a save of the design and before another
// command (`flush`). A new to-do is saved as its line is left, so that it
// has its number, and what is written after it goes into the same step.
//
// For UI tests it logs "Page opened: N2", "Page saved: N2", "Page closed",
// "Page offers: 3 item(s)" with each button's place, and PageText's lines.
class PagePanel : public QWidget {
  Q_OBJECT

public:
  // What is open: a page of this design, the Design Instructions, or a page
  // of a linked design, which is only read here.
  enum class Kind { None, Page, Instructions, Linked };

  struct Host {
    // The page with this text (null: as the design has it), as the
    // `notebook_page` query's `editor` gives it, `links` the items chosen for
    // links of the text; no lines while the model is a job's.
    std::function<PageShown(const QString& id, const QString& text, const QJsonArray& links)> read;
    // Saves the page; false when it cannot be now, with the reason shown.
    std::function<bool(const QString& id, const QString& text, const QJsonArray& links, const QJsonArray& files,
                       bool continues, bool byAgent)>
        save;
    // Runs the call once the event at hand has ended and the model is idle.
    std::function<void(std::function<void()> call)> later;
    std::function<QImage(const QString& name)> picture;
    std::function<QJsonArray(const QString& words)> items;
    std::function<void(const PageLink& link)> openLink;
    // A to-do's box or its mark in the margin clicked; `link` the line's
    // first link that has a place.
    std::function<void(const PageLine& line)> check;
    std::function<void(const PageLine& line, const QJsonObject& link)> pinTodo;
    // A free name for a file, and a file's bytes read or a picture scaled to
    // fit; empty bytes when it is not taken, the reason shown.
    std::function<QString(const QString& name)> freeName;
    std::function<QByteArray(const QByteArray& bytes, QString& name)> fitPicture;
    std::function<QByteArray(const QString& path)> readFile;
    std::function<void(bool picture)> chooseFile;
    std::function<void()> namePlace; // New Named Place at what is selected
    std::function<void(const QString& action)> act; // plan, run, share, open_linked
  };

  explicit PagePanel(QWidget* parent = nullptr);
  void setHost(Host host);

  // Opens a page; what was open is saved first. `where` says where it is
  // ("Bracket › Tests"). `readOnly`: the window takes no change.
  bool open(Kind kind, const QString& id, const QString& name, const QString& where, bool readOnly);
  // A linked design's page, read from its file.
  void openLinked(const QString& name, const QString& where, const PageShown& page);
  // After the design changed: the page as it is now, what is written and
  // not saved left alone.
  void follow(const QString& name, const QString& where, bool readOnly);
  // The page is gone from the design.
  void closePage();
  // Saves what is written; false when it could not be.
  bool flush();
  bool unsaved() const;

  Kind kind() const { return m_kind; }
  QString page() const { return m_id; }
  PageText* text() const { return m_text; }
  void goToLine(int line);
  // Whether a page is being written: the last place the keyboard was in, so
  // that a click in the view offers its links.
  bool writing() const { return m_writing && (m_kind == Kind::Page); }
  // The items at the place clicked (`link_items` with `at`); `canName`: it
  // may get a Named Place.
  void offer(const QJsonArray& items, bool canName);
  void insertLink(const QString& name, const QJsonObject& target, bool embed);
  // Files and pictures into the page, saved with it.
  void insertFiles(const QStringList& paths);
  void insertPicture(const QByteArray& bytes, const QString& name);
  // Plan and Run: whether they can be used, and why not.
  void setAssistant(bool ready, const QString& why);

protected:
  void focusInEvent(QFocusEvent* event) override;

private:
  bool save(bool continues);
  bool insertFile(const QByteArray& bytes, const QString& name, bool picture);
  void clearOffer();
  void logOffers();
  void showState();

  Host m_host;
  Kind m_kind = Kind::None;
  QString m_id;
  QString m_saved;       // the text as the design has it
  bool m_continues = false; // the last save was in this stretch
  bool m_saving = false;
  bool m_writing = false;
  bool m_readOnly = false;
  bool m_assistant = false;
  QStringList m_loggedOffers;
  QLabel* m_name = nullptr;
  QLabel* m_where = nullptr;
  QWidget* m_tools = nullptr;
  QWidget* m_offer = nullptr;
  QHBoxLayout* m_offerRow = nullptr;
  QWidget* m_notice = nullptr;
  QLabel* m_noticeText = nullptr;
  QPushButton* m_noticeButton = nullptr;
  QPushButton* m_plan = nullptr;
  QPushButton* m_run = nullptr;
  PageText* m_text = nullptr;
};

} // namespace mitcad
