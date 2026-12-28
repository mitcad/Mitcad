// SPDX-License-Identifier: MIT
#pragma once

// Interference's Accept Overlap… and Edit… (mitcad#7242,
// app/command-notes/accepted-overlaps.md): why an overlap is meant, for
// which placements it is accepted and how far it may grow before the check
// tells it again.

#include <optional>

#include <QDialog>
#include <QString>

class QLineEdit;
class QRadioButton;

namespace mitcad {

class DecimalSpinBox;

// What the dialog asks for.
struct AcceptedOverlapChoice {
  QString note;
  bool every = false;       // Every Placement of Both, else This Placement
  double volumeLimit = 10.0; // percent of the accepted volume
  double depthLimit = 0.01;  // mm
};

class AcceptOverlapDialog : public QDialog {
public:
  // `about`: what is accepted ("Plate × Pin: 3.14 mm³", "3 overlaps").
  // `placed`: a component places one of the bodies, so that the placements
  // are asked for; not asked for an overlap accepted already (`edited`).
  // The depth is shown and typed in the design's length unit `unit`. Logged
  // "Accept overlap dialog: <about>".
  AcceptOverlapDialog(const QString& about, const AcceptedOverlapChoice& now, bool placed, bool edited,
                      const QString& unit, QWidget* parent = nullptr);

  // As chosen; a limit that was not touched is exactly the one given.
  AcceptedOverlapChoice choice() const;

private:
  AcceptedOverlapChoice m_given;
  double m_unitSize = 1.0; // of the depth's unit, mm
  QLineEdit* m_note = nullptr;
  QRadioButton* m_every = nullptr;
  DecimalSpinBox* m_volume = nullptr;
  DecimalSpinBox* m_depth = nullptr;
  double m_shownVolume = 0.0;
  double m_shownDepth = 0.0;
};

} // namespace mitcad
