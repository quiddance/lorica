// Standalone adapter exercise using only synthetic inventory and geometry.
// Link with the matching SDK and run once for each startup choice.
#include "../chromium/lorica_signals.h"

#include <array>
#include <cassert>
#include <memory>

struct Permission {
  bool has_browser_permission;
};
struct Device {
  std::string device_id;
};
struct Voice {
  bool is_default;
};
struct Rect {
  int x, y, w, h;
  void set_x(int value) { x = value; }
  void set_y(int value) { y = value; }
  bool operator==(const Rect&) const = default;
};

struct Info {
  Rect rect, available_rect;
  unsigned depth;
  bool is_monochrome = false;
  bool operator==(const Info&) const = default;
};

int main(int argc, char**) {
  const bool enabled = argc > 1;
  assert(lorica_webgl_startup(enabled, true, true) == enabled);
  assert(lorica_browser_signals_active() == enabled);
  assert(lorica_webgl_startup(!enabled, true, true) == enabled);
  using namespace lorica::signals;
  const std::string languages = "sr-Latn-RS,fr,en";
  assert(Languages(enabled, languages) == (enabled ? "sr-Latn-RS" : languages));
  unsigned calls = 0;
  auto normalize = [&](const std::string& stored) {
    assert(stored == "de,fr");
    ++calls;
    return std::string("de-DE,de,en-US,en");
  };
  assert(Languages(enabled, "de,fr", false, normalize) ==
         (enabled ? "de" : "de,fr"));
  assert(Languages(enabled, "de,fr", true, normalize) ==
         (enabled ? "de-DE" : "de,fr"));
  assert(calls == (enabled ? 1u : 0u));
  const Rect screen{-1920, 0, 1920, 1080};
  const Rect work{-1920, 25, 1920, 990};
  assert(ScreenRect(enabled, true, true, screen, work) == work);
  assert(ScreenRect(enabled, false, false, screen, work) == screen);
  assert(ScreenRect(enabled, false, true, screen, work) ==
         (enabled ? Rect{0, 0, 1920, 1080} : work));
  assert(Depth(enabled, false, 30) == (enabled ? 24u : 30u));
  assert(Depth(enabled, true, 30) == 30);
  assert(Depth(enabled, false, 1, true) == 1);
  assert(ColorBits(enabled, 10) == (enabled ? 8 : 10));
  const Info a{screen, work, 30}, b{screen, screen, 24};
  auto equal = [](const Info& x, const Info& y) { return x == y; };
  assert(EqualScreens(enabled, a, b, equal) == enabled);
  assert(!EqualScreens(enabled, a, Info{work, work, 30}, equal));
  std::vector<std::unique_ptr<Voice>> voices;
  for (bool primary : {true, false, false})
    voices.emplace_back(new Voice{primary});
  FilterVoices(voices);
  assert(voices.size() == (enabled ? 1 : 3) && voices.front()->is_default);
  for (bool granted : {false, true, false}) {
    std::array<Permission, 3> permissions{{{granted}, {granted}, {false}}};
    const std::vector<Device> inputs =
        granted ? std::vector<Device>{{"first"}, {"second"}}
                : std::vector<Device>{{""}};
    std::vector<std::vector<Device>> devices{inputs, inputs, {{"sink"}}};
    FilterInventory(permissions, 2, devices);
    for (auto i : {0, 1}) {
      assert(devices[i].size() == (granted ? 2 : enabled ? 0 : 1));
      if (granted)
        assert(devices[i][1].device_id == "second");
    }
    assert(devices[2].size() == 1 && devices[2][0].device_id == "sink");
    devices[2].clear();
    FilterDevices(false, true, devices[2]);
    assert(devices[2].empty());
  }
}
