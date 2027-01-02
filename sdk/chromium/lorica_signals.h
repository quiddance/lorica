#ifndef LORICA_SIGNALS_H_
#define LORICA_SIGNALS_H_

#include <algorithm>
#include <string>
#include <vector>

#include "lorica_sdk.h"

namespace lorica::signals {

inline std::string Languages(bool enabled, const std::string& native) {
  auto range = lorica_signal_languages(
      enabled, reinterpret_cast<const uint8_t*>(native.data()), native.size());
  return native.substr(range.start, range.length);
}

// Some speculative requests and local variant matchers receive stored
// preferences directly. Apply the same browser normalization as a private
// navigation before selecting a tag, without changing the native off path.
template <typename PrivateList>
std::string Languages(bool enabled, const std::string& stored,
                      bool private_profile, PrivateList normalize) {
  if (!enabled)
    return stored;
  return Languages(true, private_profile ? normalize(stored) : stored);
}

// Keep the template independent of Blink's String type. Do not truncate
// embedded NULs, normalize lookalikes or consult any installed-font list.
template <typename Name>
bool Font(bool enabled, const Name& family, bool generic = false) {
  if (!enabled || generic)
    return true;
  auto bytes = family.Utf8();
  return lorica_signal_font(enabled, generic,
                            reinterpret_cast<const uint8_t*>(bytes.data()),
                            bytes.size());
}

template <typename Rect>
Rect ScreenRect(bool enabled, bool detailed, bool available,
                const Rect& screen, const Rect& work) {
  if (!available)
    return screen;
  if (!lorica_signal_display(enabled, detailed, false).hide_work_area)
    return work;
  Rect result = screen;
  result.set_x(0);
  result.set_y(0);
  return result;
}

inline unsigned Depth(bool enabled, bool detailed, unsigned native,
                      bool monochrome = false) {
  auto bits = lorica_signal_display(enabled, detailed, monochrome).color_bits;
  return bits ? 3 * bits : native;
}

inline int ColorBits(bool enabled, int native) {
  auto bits = lorica_signal_display(enabled, false, false).color_bits;
  return bits ? static_cast<int>(bits) : native;
}

// Only project ordinary window.screen events. ScreenDetailed retains
// native geometry and its permission-gated change notifications.
template <typename Info, typename Equal>
bool EqualScreens(bool enabled, const Info& before, const Info& after,
                  Equal equal) {
  if (!enabled)
    return equal(before, after);
  auto exposed = [](Info info) {
    info.available_rect = ScreenRect(true, false, true, info.rect,
                                    info.available_rect);
    info.depth = Depth(true, false, info.depth, info.is_monochrome);
    return info;
  };
  return equal(exposed(before), exposed(after));
}

template <typename Voices>
void FilterVoices(Voices& voices) {
  const bool enabled = lorica_browser_signals_active();
  std::erase_if(voices, [enabled](const auto& voice) {
    return !lorica_signal_voice(enabled, voice->is_default);
  });
}

// Chromium translates unauthorized inventory to a single anonymous entry.
// Check after it has reinstated explicitly selected audio outputs. Never
// expose a new ID or change indices of devices that have capabilities.
template <typename Devices>
void FilterDevices(bool granted, bool outputs, Devices& devices) {
  const bool enabled = lorica_browser_signals_active();
  std::erase_if(devices, [=](const auto& device) {
    return !lorica_signal_device(enabled, granted,
                                 outputs && !device.device_id.empty());
  });
}

template <typename Permissions, typename Inventory>
void FilterInventory(const Permissions& permissions, size_t outputs,
                     Inventory& inventory) {
  for (size_t i = 0; i < inventory.size(); ++i)
    FilterDevices(permissions[i].has_browser_permission, i == outputs,
                  inventory[i]);
}

}  // namespace lorica::signals
#endif
