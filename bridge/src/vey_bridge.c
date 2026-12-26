#include "vey_bridge.h"

#include <stdlib.h>
#include <string.h>

#include "fast_opus.h"
#include "lrc_pipeline.h"
#include "yt_ffi.h"

/* lrc_ffi_* is the public C ABI implemented by vey-lrc/libs/pipeline/src/ffi.c. */
extern void  lrc_ffi_client_free(void *ctx);
extern void  lrc_ffi_string_free(char *s);
extern void *lrc_ffi_client_new(void);
extern char *lrc_ffi_provider_catalog(void);
extern char *lrc_ffi_normalize_lyrics_text(const char *text);
extern char *lrc_ffi_validate_candidate(const char *ref_text, const char *cand_text);
extern char *lrc_ffi_parse_track_url(const char *url);
extern char *lrc_ffi_one(const char *provider, const char *raw,
                         const char *title, const char *artist, const char *album);
extern int lrc_ffi_resolve_context(void *ctx, const char *query_json,
                                   char **out_query_json, char **out_meta_json,
                                   char *err, size_t err_cap);
extern int lrc_ffi_fetch_provider(void *ctx, const char *provider,
                                  const char *query_json, char **out_alts_json,
                                  char *err, size_t err_cap);
extern int lrc_ffi_resolve_lyrics(void *ctx, const char *query_json,
                                  void (*progress_cb)(const char *json, void *user),
                                  void *user, char **out_resp_json,
                                  char *err, size_t err_cap);
extern char *lrc_ffi_compare_ytm(void *ctx, const char *const *ids, size_t id_count,
                                 const char *album,
                                 void (*progress_cb)(size_t done, size_t total,
                                                     const char *cand_json, void *user),
                                 void *user);

/* ------------------------------------------------------------- lifecycle -- */

const char *vey_bridge_version(void) {
    return VEY_BRIDGE_VERSION;
}

int vey_bridge_init(const char *solver_lib_js) {
    return (int)yt_ffi_init(solver_lib_js);
}

void vey_bridge_prewarm(void) {
    yt_ffi_prewarm_async();
}

void vey_bridge_shutdown(void) {
    yt_ffi_shutdown();
}

bool vey_bridge_ytm_ready(void) {
    return yt_ffi_fast_path_ready();
}

/* --------------------------------------------------------------- memory -- */

void vey_bridge_bytes_free(uint8_t *ptr) {
    free(ptr);
}

void vey_bridge_string_free(char *ptr) {
    free(ptr);
}

/* ------------------------------------------------- YouTube Music / yt_ffi - */

char *vey_bridge_ytm_parse_search_json(const char *json_str) {
    return yt_ffi_parse_search_json(json_str);
}

char *vey_bridge_ytm_parse_suggestions_json(const char *json_str) {
    return yt_ffi_parse_suggestions_json(json_str);
}

int vey_bridge_ytm_extract_audio_webm(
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
    size_t err_cap) {
    return (int)yt_ffi_extract_audio_webm(
        video_id, cookie, on_prefix, user, out_webm, out_len,
        out_duration_secs, out_title, out_artist, err, err_cap);
}

int vey_bridge_ytm_extract_audio_with_tokens(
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
    size_t err_cap) {
    return (int)yt_ffi_extract_audio_with_tokens(
        video_id, cookie, visitor, player_token, streaming_token,
        on_prefix, user, out_webm, out_len,
        out_duration_secs, out_title, out_artist, err, err_cap);
}

int vey_bridge_ytm_extract_video_mp4(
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
    size_t err_cap) {
    return (int)yt_ffi_extract_video_mp4(
        video_id, cookie, max_height, on_prefix, user,
        out_mp4, out_len, out_width, out_height, err, err_cap);
}

/* -------------------------------------------------- lyrics / vey-lrc FFI -- */

void *vey_bridge_lyrics_client_new(void) {
    return lrc_ffi_client_new();
}

void vey_bridge_lyrics_client_free(void *client) {
    lrc_ffi_client_free(client);
}

char *vey_bridge_lyrics_provider_catalog(void) {
    return lrc_ffi_provider_catalog();
}

char *vey_bridge_lyrics_normalize_text(const char *text) {
    return lrc_ffi_normalize_lyrics_text(text);
}

char *vey_bridge_lyrics_validate_candidate(const char *reference_text,
                                           const char *candidate_text) {
    return lrc_ffi_validate_candidate(reference_text, candidate_text);
}

char *vey_bridge_lyrics_parse_track_url(const char *url) {
    return lrc_ffi_parse_track_url(url);
}

char *vey_bridge_lyrics_one(const char *provider, const char *raw,
                            const char *title, const char *artist,
                            const char *album) {
    return lrc_ffi_one(provider, raw, title, artist, album);
}

int vey_bridge_lyrics_resolve_context(void *client, const char *query_json,
                                      char **out_query_json,
                                      char **out_meta_json,
                                      char *err, size_t err_cap) {
    return lrc_ffi_resolve_context(client, query_json, out_query_json,
                                   out_meta_json, err, err_cap);
}

int vey_bridge_lyrics_fetch_provider(void *client, const char *provider,
                                     const char *query_json,
                                     char **out_alts_json,
                                     char *err, size_t err_cap) {
    return lrc_ffi_fetch_provider(client, provider, query_json,
                                  out_alts_json, err, err_cap);
}

int vey_bridge_lyrics_resolve(void *client, const char *query_json,
                              vey_bridge_lyrics_progress_fn on_progress,
                              void *user, char **out_json,
                              char *err, size_t err_cap) {
    return lrc_ffi_resolve_lyrics(client, query_json, on_progress, user,
                                  out_json, err, err_cap);
}

char *vey_bridge_lyrics_compare_ytm(void *client, const char *const *video_ids,
                                    size_t id_count, const char *album,
                                    vey_bridge_compare_progress_fn on_progress,
                                    void *user) {
    return lrc_ffi_compare_ytm(client, video_ids, id_count, album,
                               on_progress, user);
}

/* -------------------------------------------------- audio / fast-opus ---- */

uint32_t vey_bridge_opus_version(void) {
    return fo_version();
}

const char *vey_bridge_opus_platform_name(void) {
    return fo_platform_name();
}

int vey_bridge_opus_platform(void) {
    return (int)fo_platform();
}

int vey_bridge_opus_create(void **out_engine, uint32_t channels,
                           uint32_t sample_rate, int float_pcm) {
    fo_config cfg;
    memset(&cfg, 0, sizeof cfg);
    cfg.channels = channels;
    cfg.target_sample_rate = sample_rate;
    cfg.format = float_pcm ? FO_PCM_FLOAT : FO_PCM_S16;
    cfg.quality = FO_RESAMPLE_HQ;
    return (int)fo_create(out_engine, &cfg);
}

void vey_bridge_opus_destroy(void *engine) {
    fo_destroy(engine);
}

int vey_bridge_opus_open_memory(void *engine, const uint8_t *data, size_t len) {
    return (int)fo_open_memory(engine, data, len);
}

int64_t vey_bridge_opus_read_pcm(void *engine, void *pcm, size_t max_frames) {
    return fo_read_pcm(engine, pcm, max_frames);
}
