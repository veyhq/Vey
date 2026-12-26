/*
 * vey_bridge.h - shared C ABI for the Vey C engine and service stack.
 *
 * The bridge gives the Rust core (desktop) and Kotlin/JNI (Android) one stable
 * entry point over:
 *   - fast-tube: YouTube Music parsing/extraction (yt_ffi)
 *   - vey-lrc:   keyless lyrics provider pipeline (lrc_ffi)
 *   - fast-opus: Opus/Ogg decoding and PCM output (fo_*)
 *
 * Status codes are 0 on success. Engine-specific failures are negative values
 * from the underlying library. Strings and byte buffers returned through an
 * out-parameter are owned by the caller and released with
 * vey_bridge_string_free / vey_bridge_bytes_free.
 */
#ifndef VEY_BRIDGE_H
#define VEY_BRIDGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#if defined(_WIN32) && defined(VEY_BRIDGE_SHARED)
#  if defined(VEY_BRIDGE_EXPORTS)
#    define VEY_BRIDGE_API __declspec(dllexport)
#  else
#    define VEY_BRIDGE_API __declspec(dllimport)
#  endif
#elif defined(__GNUC__) && defined(VEY_BRIDGE_SHARED)
#  define VEY_BRIDGE_API __attribute__((visibility("default")))
#else
#  define VEY_BRIDGE_API
#endif

#define VEY_BRIDGE_VERSION "0.5.0"

/* Default local service ports (svc-gateway, svc-lyrics, svc-ytm, svc-library). */
#define VEY_BRIDGE_GATEWAY_PORT 4173
#define VEY_BRIDGE_LYRICS_PORT  4174
#define VEY_BRIDGE_YTM_PORT     4175
#define VEY_BRIDGE_LIBRARY_PORT 4176

/* ------------------------------------------------------------- lifecycle -- */

VEY_BRIDGE_API const char *vey_bridge_version(void);

/* Initializes the native engine. solver_lib_js may be NULL to defer BotGuard
 * solver loading; pass the player/solver JS to enable the fast path. */
VEY_BRIDGE_API int vey_bridge_init(const char *solver_lib_js);
VEY_BRIDGE_API void vey_bridge_prewarm(void);
VEY_BRIDGE_API void vey_bridge_shutdown(void);
VEY_BRIDGE_API bool vey_bridge_ytm_ready(void);

/* --------------------------------------------------------------- memory -- */

VEY_BRIDGE_API void vey_bridge_bytes_free(uint8_t *ptr);
VEY_BRIDGE_API void vey_bridge_string_free(char *ptr);

/* ------------------------------------------------- YouTube Music / yt_ffi - */

typedef void (*vey_bridge_prefix_fn)(const void *prefix, size_t len, void *user);

VEY_BRIDGE_API char *vey_bridge_ytm_parse_search_json(const char *json_str);
VEY_BRIDGE_API char *vey_bridge_ytm_parse_suggestions_json(const char *json_str);

VEY_BRIDGE_API int vey_bridge_ytm_extract_audio_webm(
    const char *video_id,
    const char *cookie,
    vey_bridge_prefix_fn on_prefix,
    void *user,
    uint8_t **out_webm,
    size_t *out_len,
    uint64_t *out_duration_secs,
    char **out_title,
    char **out_artist,
    char *err,
    size_t err_cap);

VEY_BRIDGE_API int vey_bridge_ytm_extract_audio_with_tokens(
    const char *video_id,
    const char *cookie,
    const char *visitor,
    const char *player_token,
    const char *streaming_token,
    vey_bridge_prefix_fn on_prefix,
    void *user,
    uint8_t **out_webm,
    size_t *out_len,
    uint64_t *out_duration_secs,
    char **out_title,
    char **out_artist,
    char *err,
    size_t err_cap);

VEY_BRIDGE_API int vey_bridge_ytm_extract_video_mp4(
    const char *video_id,
    const char *cookie,
    uint32_t max_height,
    vey_bridge_prefix_fn on_prefix,
    void *user,
    uint8_t **out_mp4,
    size_t *out_len,
    uint32_t *out_width,
    uint32_t *out_height,
    char *err,
    size_t err_cap);

/* -------------------------------------------------- lyrics / vey-lrc FFI -- */

typedef void (*vey_bridge_lyrics_progress_fn)(const char *json, void *user);
typedef void (*vey_bridge_compare_progress_fn)(
    size_t done, size_t total, const char *candidate_json, void *user);

VEY_BRIDGE_API void *vey_bridge_lyrics_client_new(void);
VEY_BRIDGE_API void vey_bridge_lyrics_client_free(void *client);

VEY_BRIDGE_API char *vey_bridge_lyrics_provider_catalog(void);
VEY_BRIDGE_API char *vey_bridge_lyrics_normalize_text(const char *text);
VEY_BRIDGE_API char *vey_bridge_lyrics_validate_candidate(
    const char *reference_text, const char *candidate_text);
VEY_BRIDGE_API char *vey_bridge_lyrics_parse_track_url(const char *url);
VEY_BRIDGE_API char *vey_bridge_lyrics_one(
    const char *provider,
    const char *raw,
    const char *title,
    const char *artist,
    const char *album);

VEY_BRIDGE_API int vey_bridge_lyrics_resolve_context(
    void *client,
    const char *query_json,
    char **out_query_json,
    char **out_meta_json,
    char *err,
    size_t err_cap);

VEY_BRIDGE_API int vey_bridge_lyrics_fetch_provider(
    void *client,
    const char *provider,
    const char *query_json,
    char **out_alts_json,
    char *err,
    size_t err_cap);

VEY_BRIDGE_API int vey_bridge_lyrics_resolve(
    void *client,
    const char *query_json,
    vey_bridge_lyrics_progress_fn on_progress,
    void *user,
    char **out_json,
    char *err,
    size_t err_cap);

VEY_BRIDGE_API char *vey_bridge_lyrics_compare_ytm(
    void *client,
    const char *const *video_ids,
    size_t id_count,
    const char *album,
    vey_bridge_compare_progress_fn on_progress,
    void *user);

/* -------------------------------------------------- audio / fast-opus ---- */

VEY_BRIDGE_API uint32_t vey_bridge_opus_version(void);
VEY_BRIDGE_API const char *vey_bridge_opus_platform_name(void);
VEY_BRIDGE_API int vey_bridge_opus_platform(void);

/* Creates a pull-mode engine. channels 0 = stereo, sample_rate 0 = 48000,
 * float_pcm != 0 selects float32 samples instead of signed 16-bit. */
VEY_BRIDGE_API int vey_bridge_opus_create(
    void **out_engine,
    uint32_t channels,
    uint32_t sample_rate,
    int float_pcm);
VEY_BRIDGE_API void vey_bridge_opus_destroy(void *engine);
VEY_BRIDGE_API int vey_bridge_opus_open_memory(
    void *engine, const uint8_t *data, size_t len);
VEY_BRIDGE_API int64_t vey_bridge_opus_read_pcm(
    void *engine, void *pcm, size_t max_frames);

#ifdef __cplusplus
}
#endif

#endif /* VEY_BRIDGE_H */
