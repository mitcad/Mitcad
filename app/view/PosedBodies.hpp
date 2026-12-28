// SPDX-License-Identifier: MIT
#pragma once

// Shown bodies posed for a moment (mitcad#7018): a component dragged, a
// joint animated, a motion study played. PoseBase has the bodies as shown
// when the motion began, by the occurrences that place them; a frame names
// the bodies that stand elsewhere. PoseShown knows the frame the view shows,
// so that the next one gives it only the bodies that moved now or before,
// not the whole list. `Body` is the view's BodyDisplay (a test's its own):
// its `occurrence` path, its `placement` and its `nestCopy`.

#include <cstddef>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mitcad {

template <typename Body>
class PoseBase {
public:
  using Placement = decltype(Body::placement);
  // The bodies that stand elsewhere, by their places in bodies().
  using Moved = std::map<std::size_t, Placement>;

  PoseBase() : PoseBase(std::vector<Body>()) {}
  explicit PoseBase(std::vector<Body> bodies) {
    auto made = std::make_shared<Data>();
    made->bodies = std::move(bodies);
    for (std::size_t i = 0; i < made->bodies.size(); ++i) {
      const Body& body = made->bodies[i];
      // A copy nested on a stock sheet stays there (mitcad#3758).
      if (!body.nestCopy.empty()) {
        continue;
      }
      const std::string& path = body.occurrence;
      made->at[path].push_back(i);
      made->under[path].push_back(i);
      for (std::size_t end = path.rfind('/'); end != std::string::npos && end > 0; end = path.rfind('/', end - 1)) {
        made->under[path.substr(0, end)].push_back(i);
      }
    }
    m_data = std::move(made);
  }

  const std::vector<Body>& bodies() const { return m_data->bodies; }
  // The bodies an occurrence places itself, and those with the ones in the
  // occurrences in it.
  std::vector<std::size_t> at(const std::string& occurrence) const { return found(m_data->at, occurrence); }
  std::vector<std::size_t> under(const std::string& occurrence) const { return found(m_data->under, occurrence); }
  // All of them, those moved where they stand.
  std::vector<Body> posed(const Moved& moved) const {
    std::vector<Body> bodies = m_data->bodies;
    for (const auto& [index, placement] : moved) {
      bodies[index].placement = placement;
    }
    return bodies;
  }
  // The same bodies of the same motion's start.
  bool sameAs(const PoseBase& other) const { return m_data == other.m_data; }

private:
  using Places = std::unordered_map<std::string, std::vector<std::size_t>>;
  struct Data {
    std::vector<Body> bodies;
    Places at;
    Places under;
  };
  static std::vector<std::size_t> found(const Places& places, const std::string& occurrence) {
    const auto place = places.find(occurrence);
    return place == places.end() ? std::vector<std::size_t>() : place->second;
  }
  std::shared_ptr<const Data> m_data;
};

template <typename Body>
class PoseShown {
public:
  using Base = PoseBase<Body>;
  using Moved = typename Base::Moved;

  void shown(const Base& base, const Moved& moved) {
    m_base = base;
    m_moved = moved;
  }
  // Another list of bodies is shown.
  void forget() {
    m_base.reset();
    m_moved.clear();
  }
  // The bodies the view has to place for this frame: those moved, and those
  // the frame shown has elsewhere, back where they were. None while the view
  // shows no frame of this motion: the whole list then.
  std::optional<Moved> toPlace(const Base& base, const Moved& moved) const {
    if (!m_base || !m_base->sameAs(base)) {
      return std::nullopt;
    }
    Moved places = moved;
    for (const auto& [index, placement] : m_moved) {
      places.emplace(index, base.bodies()[index].placement); // unless it moves now
    }
    return places;
  }

private:
  std::optional<Base> m_base;
  Moved m_moved;
};

} // namespace mitcad
