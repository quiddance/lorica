#ifndef LORICA_SDK_H_
#define LORICA_SDK_H_

#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
  bool ads, trackers, player_ads;
} LoricaSitePolicy;
typedef struct {
  bool current, page_alive, web, network, cached, service_worker, prefetched;
} LoricaResponse;
typedef struct {
  uint64_t ready, automatic, checking, failed, last_success, next_attempt;
  uint64_t extra_lists;
} LoricaListStatus;
enum { kLoricaMaxAliases = 8 };

// Browser sequence only. Zero is unavailable. Retire on navigation or
// detachment. Closing the owner invalidates every remaining binding.
typedef struct LoricaSession LoricaSession;
typedef struct {
  bool requested, site_exception, documents_and_frames, workers;
} LoricaFingerprintPolicy;
LoricaSession* lorica_session_open(bool off_the_record);
void lorica_session_close(LoricaSession* session);
uint64_t lorica_bind_graphics(LoricaSession* session, bool off_the_record,
                              const uint8_t* partition, size_t length,
                              const char* origin, LoricaFingerprintPolicy policy);
uint64_t lorica_canvas_choices(const LoricaSession*, uint64_t binding);
// Exclusive, unpremultiplied output only. Formats: RGBA8, BGRA8, RGBA F16, RGBA F32.
bool lorica_canvas_read(uint64_t choices, uint8_t* data, size_t length,
                        size_t width, size_t height, size_t stride, uint8_t format);
typedef struct {
  bool debug_renderer, adapter_identity;
} LoricaGpuDisclosure;
typedef struct {
  size_t alignment, row_length, skip_rows, skip_pixels;
} LoricaPack;
LoricaGpuDisclosure lorica_gpu_disclosure(bool enabled);
typedef struct {
  size_t start, stride, bytes;
} LoricaLayout;
LoricaLayout lorica_webgl_layout(size_t length, size_t width, size_t height,
                                  LoricaPack pack);
uint64_t lorica_audio_choices(const LoricaSession*, uint64_t binding);
// Only the written prefix of exclusive analyser or completed offline output.
void lorica_audio_floats(uint64_t choices, float* output, size_t count);
void lorica_audio_bytes(uint64_t choices, uint8_t* output, size_t count);
void lorica_retire_binding(LoricaSession* session, uint64_t binding);
bool lorica_same_scope(const LoricaSession* session, uint64_t a, uint64_t b);

typedef struct {
  bool hide_work_area;
  uint32_t color_bits;
} LoricaDisplay;
typedef struct {
  size_t start, length;
} LoricaLanguageRange;
bool lorica_browser_signals_active(void);
uint32_t lorica_signal_processors(bool enabled, uint32_t native_count);
float lorica_signal_memory(bool enabled, float native_gib);
LoricaDisplay lorica_signal_display(bool enabled, bool detailed, bool monochrome);
bool lorica_signal_voice(bool enabled, bool is_default);
bool lorica_signal_device(bool enabled, bool granted, bool selected_output);
bool lorica_signal_font(bool enabled, bool generic, const uint8_t* data, size_t length);
LoricaLanguageRange lorica_signal_languages(bool enabled, const uint8_t* data,
                                             size_t length);

bool lorica_webgl_startup(bool requested, bool documents_and_frames, bool workers);
LoricaSitePolicy lorica_site_policy(bool ads, bool trackers,
                                    uint8_t allowed, bool paused);
bool lorica_accept_aliases(LoricaResponse facts, size_t count);
uint8_t lorica_aliases(const char* url, const char* top, const char* source,
                       const char* kind, const char* method, bool ads,
                       bool trackers, const char* const* names, size_t count);
uint8_t lorica_matches(const char* url, const char* source, const char* kind,
                       const char* method, bool ads, bool trackers);
void lorica_stylesheet(const char* url, const char* top, bool child, bool ads,
                       bool trackers, void* context,
                       void (*copy)(void*, const uint8_t*, size_t));
size_t lorica_navigation(const char* source, const char* target,
                         const char* method, bool top_level, bool user_link,
                         bool trackers, uint8_t* output, size_t capacity);
// Optional. Caller verifies primary user link eligibility before entry.
size_t lorica_navigation_extended(const char* source, const char* target,
    const char* method, const void* context,
    bool (*allowed)(const void*, const uint8_t*, size_t),
    uint8_t* output, size_t capacity);
bool lorica_should_upgrade(const char* target);
LoricaListStatus lorica_list_status(void);
bool lorica_check_now(void);
bool lorica_packs_supported(void);
uint8_t lorica_suggest_pack(const char* locale);
uint64_t lorica_pack_revision(uint8_t bit);
// Apply the process selection before resolving site policy. Reapply both
// together on the browser sequence whenever global preferences change.
void lorica_select_packs(uint8_t mask, bool ads, void (*notify)(void));
uint64_t lorica_revision(void);
void lorica_automatic_updates(bool enabled);

#ifdef __cplusplus
}  // extern "C"
#endif
#endif  // LORICA_SDK_H_
