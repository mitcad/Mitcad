// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <memory>
#include <type_traits>
#include <utility>

namespace mitcad {

// A widget's callback that may open a menu or a dialog (mitcad#7207). Their
// event loop runs inside the call, and there the widget itself can go: the
// Start page makes its cards again when a read of the projects ends. With a
// plain std::function member the function would go with the widget while it
// runs, and what its lambda captured (the card's design) would be freed
// memory once the menu closes. This one keeps the function, and so its
// captures, until the call has returned, whatever became of the widget.
//
// Only the captures are kept: a captured `this` or widget pointer is its
// owner's to guard.
template <typename Signature>
class KeptCallback;

template <typename Result, typename... Args>
class KeptCallback<Result(Args...)> {
public:
  using Function = std::function<Result(Args...)>;

  KeptCallback() = default;
  // From a lambda or a std::function, as a std::function is made.
  // (std::conjunction: Function is not asked about a KeptCallback itself.)
  template <typename Call, typename = std::enable_if_t<
                               std::conjunction_v<std::negation<std::is_same<std::decay_t<Call>, KeptCallback>>,
                                                  std::is_constructible<Function, Call>>>>
  KeptCallback(Call&& call) {
    Function function(std::forward<Call>(call));
    if (function) {
      m_function = std::make_shared<const Function>(std::move(function));
    }
  }

  explicit operator bool() const { return m_function != nullptr; }

  // Called only when it is set. Nothing of `this` is read after the call.
  Result operator()(Args... args) const {
    const std::shared_ptr<const Function> kept = m_function;
    return (*kept)(std::forward<Args>(args)...);
  }

private:
  std::shared_ptr<const Function> m_function;
};

} // namespace mitcad
