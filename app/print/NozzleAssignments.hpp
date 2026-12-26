// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QWidget>

class QComboBox;
class QLabel;
class QPushButton;
class QScrollArea;

namespace mitcad {

// Nozzle assignments (mitcad#6676): the nozzle each filament of a print
// plate prints with, chosen by hand, in Plate Settings. A row per filament
// (the `print_plates` query's `filaments`): its color and name, its nozzle
// and, once it has one, the nozzle's flow. Clear takes every assignment
// away, so that the slicer's project settings decide again.
//
// The widget changes nothing itself: assigned() gives the plate's whole
// list as `edit_print_plate` takes it (`nozzles`, empty: cleared) to the
// window, which runs the command and shows the filaments the model then has.
class NozzleAssignments : public QWidget {
  Q_OBJECT

public:
  explicit NozzleAssignments(QWidget* parent = nullptr);
  ~NozzleAssignments() override;

  // The filaments to show, and how many nozzles the printer has (at least
  // two are offered, and every one assigned already).
  void setFilaments(const QJsonArray& filaments, int nozzles);
  // The assignments as the rows have them.
  QJsonArray assignments() const;

signals:
  void assigned(const QJsonArray& nozzles);

private:
  struct Row {
    QJsonObject assignment; // the material, and its appearance if it is for one
    QComboBox* nozzle = nullptr;
    QComboBox* flow = nullptr;
  };

  void changed();
  // The flow boxes of the rows with a nozzle, Clear and the note.
  void follow();

  std::vector<Row> m_rows;
  QScrollArea* m_scroll = nullptr;
  QPushButton* m_clear = nullptr;
  QLabel* m_note = nullptr;
};

// The assignments of a `print_plates` answer's plate (or of the answer, for
// the build of a design without plates) in a few words: "nozzle 1", or
// "nozzles 1, 2"; empty without any.
QString nozzlesText(const QJsonArray& nozzles);

// Whether Plate Settings has nozzles to assign: the printer has several, or
// some are assigned (`owner`: a plate, or the answer for the build).
bool nozzlesOffered(const QJsonObject& answer, const QJsonObject& owner);

} // namespace mitcad
