// SPDX-License-Identifier: MIT
#pragma once

// The panel a MitCad Cloud link to someone else's publication shows
// (mitcad#2459), in place of a question box: the publication's designs in
// the Projects panel's row style, the linked one selected; the
// publication's title, its author and its license dim under them; Cancel
// and Open as Copy (the primary button), in the platform's order. Nothing
// of a design is fetched while it shows. The window puts it in a card
// beside the Projects card (Floating) or in a dock below the Projects dock
// (Docked) and opens the chosen design as a copy
// (cloud/MainWindowCloudLinks.cpp).
//
// Keys while it has the focus: Return opens the selected design as a
// copy, Esc cancels; a double-click on a design opens it as a copy.
//
// Object names for the UI tests: cloudLinkPanel, cloudLinkDesigns (the
// list), cloudLinkOpenCopy, cloudLinkCancel. Logs: "Cloud link panel:
// selected <path>" (a design chosen in the list), and where its parts are
// when they moved (main window coordinates): "Cloud link panel open at
// x,y", "Cloud link panel cancel at x,y", "Cloud link panel design <path>
// at x,y" for each row in sight.

#include <QString>
#include <QVector>
#include <QWidget>

class QAbstractButton;
class QKeyEvent;
class QLabel;
class QTreeWidget;

namespace mitcad {

class CloudLinkPanel : public QWidget {
  Q_OBJECT

public:
  // A design of the publication: its file id and its path in the project.
  struct Design {
    QString id;
    QString path;
  };

  explicit CloudLinkPanel(QWidget* parent = nullptr);

  // Shows the publication: its designs (in their order), `selected` the
  // linked one's index (the first when out of range), its title, author
  // and license (each line left out when empty, the license said as
  // missing).
  void showPublication(const QString& title, const QString& author, const QString& licence,
                       const QVector<Design>& designs, int selected);
  // The index of the selected design, -1 none.
  int chosen() const;
  // The height of the rows, the lines and the buttons: the card's content.
  int contentHeight() const;
  // Logs where the buttons and the rows are, when they moved.
  void logPlaces();

signals:
  // Open as Copy (the button, Return, a double-click): the design's index.
  void openRequested(int design);
  void cancelRequested();
  // The rows or the lines changed: the card's height follows.
  void contentChanged();

protected:
  void keyPressEvent(QKeyEvent* event) override;

private:
  void fitList();

  QTreeWidget* m_list = nullptr;
  QLabel* m_title = nullptr;
  QLabel* m_author = nullptr;
  QLabel* m_licence = nullptr;
  QAbstractButton* m_open = nullptr;
  QAbstractButton* m_cancel = nullptr;
  QVector<Design> m_designs;
  QString m_loggedPlaces;
};

} // namespace mitcad
