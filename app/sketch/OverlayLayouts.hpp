// SPDX-License-Identifier: MIT
#pragma once

// The dimensions and constraint symbols the sketch overlay has laid out,
// kept while nothing they depend on changes (mitcad#6625): a pointer move
// over an open sketch asks what lies under it, and the paint after it draws
// the same places, so neither lays them out again. Header only, without the
// overlay: the app's unit tests take this file alone
// (sketch_overlay_layouts).

#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QSet>
#include <QSize>
#include <QString>
#include <QStringList>

#include "../framework/LengthUnits.hpp"
#include "../framework/Selection.hpp"
#include "HoverReveal.hpp"
#include "SketchGeometry.hpp"
#include "SketchLengthText.hpp"
#include "SymbolFilter.hpp"

namespace mitcad::sketch {

// All that the places and texts of the dimensions and symbols come from, and
// which of the symbols are drawn. What SketchController::viewLogInputs
// lists, with Show points (the symbols' rows keep off the points it draws),
// the selection (a sketch of very many joints shows only the selected ones'
// symbols) and what the hover, the step list and a snap's alignment reveal.
// Something new that moves, adds or leaves out a value or a symbol joins it
// here: without it they stay, drawn and picked, at their old places.
struct OverlayLayoutKey {
  // The view: its camera (SketchView::sketchCameraKey, the camera now, also
  // before the frame that shows it), its size and its pixel ratio.
  QString camera;
  QSize size;
  double pixelRatio = 1.0;
  // The sketch as last read (SketchController::modelRevision) and the
  // overlay's showings.
  int sketch = 0;
  quint64 showings = 0;
  // What is shown.
  bool dimensions = true;
  bool constraints = true;
  bool points = false;
  SymbolFilter filter;
  // The values' texts: Dimension text, the unit and its places.
  int dimensionText = 0;
  double lengthScale = 1.0;
  NumberStyle lengthStyle;
  NumberStyle angleStyle;
  LengthDisplay lengthDisplay = LengthDisplay::Decimal;
  // A value dragged to a place of its own.
  std::optional<std::pair<QString, V2>> textOverride;
  Selection selection;
  // What is drawn though its kind is hidden, and which crowded rows are
  // unfolded.
  QString revealed;
  QSet<QString> revealedIds;
  StepReveal stepReveal;
  QStringList flashed;

  bool operator==(const OverlayLayoutKey& o) const {
    return sketch == o.sketch && showings == o.showings && size == o.size && pixelRatio == o.pixelRatio &&
           camera == o.camera && dimensions == o.dimensions && constraints == o.constraints && points == o.points &&
           filter == o.filter && dimensionText == o.dimensionText && lengthScale == o.lengthScale &&
           lengthStyle == o.lengthStyle && angleStyle == o.angleStyle && lengthDisplay == o.lengthDisplay &&
           textOverride == o.textOverride && selection == o.selection && revealed == o.revealed &&
           revealedIds == o.revealedIds && stepReveal.hovered == o.stepReveal.hovered &&
           stepReveal.selected == o.stepReveal.selected && flashed == o.flashed;
  }
  bool operator!=(const OverlayLayoutKey& o) const { return !(*this == o); }
};

// How often the dimensions and the symbols were laid out.
struct OverlayLayoutCounts {
  int dimensions = 0;
  int symbols = 0;
};

// `Dimension` and `Symbol`: one of each as laid out.
template <typename Dimension, typename Symbol>
class OverlayLayouts {
public:
  using Dimensions = std::vector<Dimension>;
  using Symbols = std::vector<Symbol>;
  // How each is worked out: the dimensions; the symbols, whose rows keep
  // clear of the dimensions' values; and of the symbols those drawn now.
  struct Makers {
    std::function<Dimensions()> dimensions;
    std::function<Symbols(const Dimensions&)> symbols;
    std::function<Symbols(const Symbols&)> shown;
  };

  // The layout for one key. Each part is worked out when it is first asked
  // for, so that a sketch without its symbols shown lays out none.
  class Layout {
  public:
    explicit Layout(OverlayLayouts& owner) : m_owner(owner) {}
    Layout(const Layout&) = delete;
    Layout& operator=(const Layout&) = delete;

    const Dimensions& dimensions() {
      if (!m_dimensions) {
        ++m_owner.m_counts.dimensions;
        m_dimensions = m_owner.m_makers.dimensions();
      }
      return *m_dimensions;
    }
    // Every symbol, also those not drawn now.
    const Symbols& symbols() {
      if (!m_symbols) {
        const Dimensions& around = dimensions();
        ++m_owner.m_counts.symbols;
        m_symbols = m_owner.m_makers.symbols(around);
      }
      return *m_symbols;
    }
    // Those drawn and picked now.
    const Symbols& shownSymbols() {
      if (!m_shown) {
        m_shown = m_owner.m_makers.shown(symbols());
      }
      return *m_shown;
    }

  private:
    OverlayLayouts& m_owner;
    std::optional<Dimensions> m_dimensions;
    std::optional<Symbols> m_symbols;
    std::optional<Symbols> m_shown;
  };

  explicit OverlayLayouts(Makers makers) : m_makers(std::move(makers)) {}
  OverlayLayouts(const OverlayLayouts&) = delete;
  OverlayLayouts& operator=(const OverlayLayouts&) = delete;

  // The layout for `key`: the kept one while the key is the same, else a new
  // one. The caller holds it while it reads its parts: another key asked for
  // meanwhile leaves them as they are.
  std::shared_ptr<Layout> at(OverlayLayoutKey key) {
    if (!m_layout || !(m_key == key)) {
      m_key = std::move(key);
      m_layout = std::make_shared<Layout>(*this);
    }
    return m_layout;
  }

  const OverlayLayoutCounts& counts() const { return m_counts; }

private:
  Makers m_makers;
  OverlayLayoutKey m_key;
  std::shared_ptr<Layout> m_layout;
  OverlayLayoutCounts m_counts;
};

} // namespace mitcad::sketch
