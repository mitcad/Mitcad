// SPDX-License-Identifier: MIT
// An accessibility client on macOS (mitcad#7362,
// tools/ui-macos-accessibility-client-test.sh): reads the application's
// focused element and every element of its windows from this process, many
// attributes in one request, over and over until SIGTERM, and asks the
// elements of the pass before again, which may be gone by then.
//
// Usage: mitcad-ax-walk <pid>
// Prints "AX client: P passes, E elements, S selected items, O obsolete
// elements" at the end. Exit 1: no pass was answered; 77: this process may
// not use the accessibility interface (System Settings, Privacy & Security,
// Accessibility), nothing was read.

#include <ApplicationServices/ApplicationServices.h>

#include <csignal>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <unistd.h>
#include <utility>
#include <vector>

namespace {

volatile std::sig_atomic_t g_stop = 0;

void onTerminate(int) { g_stop = 1; }

// A Core Foundation object, released when it goes.
template <typename T>
class Owned {
public:
  explicit Owned(T object = nullptr) : m_object(object) {}
  Owned(Owned&& other) noexcept : m_object(std::exchange(other.m_object, nullptr)) {}
  Owned& operator=(Owned&& other) noexcept {
    std::swap(m_object, other.m_object);
    return *this;
  }
  Owned(const Owned&) = delete;
  Owned& operator=(const Owned&) = delete;
  ~Owned() {
    if (m_object != nullptr) {
      CFRelease(m_object);
    }
  }
  T get() const { return m_object; }

private:
  T m_object;
};

using Element = Owned<AXUIElementRef>;

constexpr std::size_t kElementLimit = 5000;

struct Counts {
  long passes = 0;
  long elements = 0;
  long selected = 0;
  long obsolete = 0;
};

void addElements(CFTypeRef value, std::vector<Element>& to) {
  if (value == nullptr || CFGetTypeID(value) != CFArrayGetTypeID()) {
    return;
  }
  const auto* array = static_cast<CFArrayRef>(value);
  for (CFIndex i = 0; i < CFArrayGetCount(array); ++i) {
    const CFTypeRef item = CFArrayGetValueAtIndex(array, i);
    if (CFGetTypeID(item) == AXUIElementGetTypeID()) {
      to.emplace_back(static_cast<AXUIElementRef>(CFRetain(item)));
    }
  }
}

// One request for many attributes of the element (the request the reported
// crash was in): its children and selected items added to the lists.
AXError readElement(AXUIElementRef element, std::vector<Element>& children, std::vector<Element>& selected) {
  const void* names[] = {kAXChildrenAttribute, kAXSelectedChildrenAttribute, kAXRoleAttribute,
                         kAXTitleAttribute,    kAXDescriptionAttribute,      kAXValueAttribute,
                         kAXParentAttribute,   kAXPositionAttribute,         kAXSizeAttribute,
                         kAXEnabledAttribute,  kAXFocusedAttribute};
  const Owned<CFArrayRef> attributes(
      CFArrayCreate(nullptr, names, static_cast<CFIndex>(sizeof(names) / sizeof(names[0])), &kCFTypeArrayCallBacks));
  CFArrayRef answer = nullptr;
  const AXError error = AXUIElementCopyMultipleAttributeValues(element, attributes.get(), 0, &answer);
  const Owned<CFArrayRef> values(answer);
  if (error == kAXErrorSuccess && answer != nullptr && CFArrayGetCount(answer) >= 2) {
    addElements(CFArrayGetValueAtIndex(answer, 0), children);
    addElements(CFArrayGetValueAtIndex(answer, 1), selected);
  }
  return error;
}

// The focused element and the windows with everything in them; false when
// the application did not answer.
bool pass(AXUIElementRef application, std::vector<Element>& held, Counts& counts) {
  std::vector<Element> open;
  std::vector<Element> read;
  std::vector<Element> selected;
  CFTypeRef focused = nullptr;
  if (AXUIElementCopyAttributeValue(application, kAXFocusedUIElementAttribute, &focused) == kAXErrorSuccess &&
      focused != nullptr) {
    open.emplace_back(static_cast<AXUIElementRef>(focused));
  }
  CFTypeRef windows = nullptr;
  if (AXUIElementCopyAttributeValue(application, kAXWindowsAttribute, &windows) != kAXErrorSuccess) {
    return false;
  }
  const Owned<CFTypeRef> windowList(windows);
  addElements(windows, open);
  while (!open.empty() && read.size() < kElementLimit && g_stop == 0) {
    Element element = std::move(open.back());
    open.pop_back();
    readElement(element.get(), open, selected);
    read.push_back(std::move(element));
  }
  std::vector<Element> ignored;
  for (const Element& element : selected) {
    readElement(element.get(), ignored, ignored);
  }
  for (const Element& element : held) {
    if (readElement(element.get(), ignored, ignored) == kAXErrorInvalidUIElement) {
      ++counts.obsolete;
    }
  }
  ++counts.passes;
  counts.elements += static_cast<long>(read.size());
  counts.selected += static_cast<long>(selected.size());
  held = std::move(read);
  return true;
}

} // namespace

int main(int argc, char** argv) {
  const long pid = argc == 2 ? std::strtol(argv[1], nullptr, 10) : 0;
  if (pid <= 0) {
    std::fprintf(stderr, "usage: mitcad-ax-walk <pid>\n");
    return 2;
  }
  std::signal(SIGTERM, onTerminate);
  if (!AXIsProcessTrusted()) {
    std::printf("AX client: not permitted to read other applications\n");
    return 77;
  }
  const Element application(AXUIElementCreateApplication(static_cast<pid_t>(pid)));
  AXUIElementSetMessagingTimeout(application.get(), 10.0F);
  Counts counts;
  std::vector<Element> held;
  while (g_stop == 0) {
    pass(application.get(), held, counts);
    usleep(20000);
  }
  std::printf("AX client: %ld passes, %ld elements, %ld selected items, %ld obsolete elements\n", counts.passes,
              counts.elements, counts.selected, counts.obsolete);
  return counts.passes > 0 ? 0 : 1;
}
