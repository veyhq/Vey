#include "vey_bridge.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHK(cond) do { \
    if (!(cond)) { \
        fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond); \
        return 1; \
    } \
} while (0)

static const char SEARCH_FIXTURE[] =
    "{\"contents\":{\"tabbedSearchResultsRenderer\":{\"tabs\":[{\"tabRenderer\":{\"content\":"
    "{\"sectionListRenderer\":{\"contents\":["
    "{\"musicShelfRenderer\":{\"title\":{\"runs\":[{\"text\":\"Songs\"}]},\"contents\":["
      "{\"musicResponsiveListItemRenderer\":{"
        "\"flexColumns\":["
          "{\"musicResponsiveListItemFlexColumnRenderer\":{\"text\":{\"runs\":[{\"text\":\"Bumble Bee\"}]}}},"
          "{\"musicResponsiveListItemFlexColumnRenderer\":{\"text\":{\"runs\":[{\"text\":\"Bambee\"}]}}}],"
        "\"overlay\":{\"musicItemThumbnailOverlayRenderer\":{\"content\":{\"musicPlayButtonRenderer\":"
            "{\"playNavigationEndpoint\":{\"watchEndpoint\":{\"videoId\":\"ShelfVid001\"}}}}}}"
      "}}]}}"
    "]}}}}]}}}";

static const char SUGGESTION_FIXTURE[] =
    "{\"contents\":[{\"searchSuggestionsSectionRenderer\":{\"contents\":["
    "{\"searchSuggestionRenderer\":{\"navigationEndpoint\":{\"searchEndpoint\":{\"query\":\"bumble bee\"}}}}"
    "]}}]}";

int main(void) {
    CHK(vey_bridge_version() != NULL);
    CHK(strcmp(vey_bridge_version(), VEY_BRIDGE_VERSION) == 0);

    /* fast-opus metadata and pull-mode engine lifecycle. */
    CHK(vey_bridge_opus_version() != 0);
    CHK(vey_bridge_opus_platform_name() != NULL);
    void *engine = NULL;
    CHK(vey_bridge_opus_create(&engine, 0, 0, 0) == 0);
    CHK(engine != NULL);
    vey_bridge_opus_destroy(engine);

    /* fast-tube: init, parse fixtures, free, shutdown. */
    CHK(vey_bridge_init(NULL) == 0);
    CHK(!vey_bridge_ytm_ready());

    char *search = vey_bridge_ytm_parse_search_json(SEARCH_FIXTURE);
    CHK(search != NULL);
    CHK(strstr(search, "\"video_id\":\"ShelfVid001\"") != NULL);
    CHK(strstr(search, "\"title\":\"Bumble Bee\"") != NULL);
    vey_bridge_string_free(search);

    char *suggestions = vey_bridge_ytm_parse_suggestions_json(SUGGESTION_FIXTURE);
    CHK(suggestions != NULL);
    CHK(strstr(suggestions, "\"text\":\"bumble bee\"") != NULL);
    vey_bridge_string_free(suggestions);

    vey_bridge_shutdown();

    /* vey-lrc: client lifecycle, catalog, validation, and bad-query error path. */
    void *lyrics = vey_bridge_lyrics_client_new();
    CHK(lyrics != NULL);

    char *catalog = vey_bridge_lyrics_provider_catalog();
    CHK(catalog != NULL);
    CHK(catalog[0] != '\0');
    vey_bridge_string_free(catalog);

    char *normalized = vey_bridge_lyrics_normalize_text("Hello   world");
    CHK(normalized != NULL);
    vey_bridge_string_free(normalized);

    char *validated = vey_bridge_lyrics_validate_candidate(
        "hello world", "hello world");
    CHK(validated != NULL);
    CHK(strstr(validated, "\"accepted\":true") != NULL);
    vey_bridge_string_free(validated);

    char *out_json = NULL;
    char err[128] = {0};
    CHK(vey_bridge_lyrics_resolve(lyrics, "{", NULL, NULL, &out_json,
                                  err, sizeof err) != 0);
    CHK(out_json == NULL);

    vey_bridge_lyrics_client_free(lyrics);

    printf("test_vey_bridge: ALL PASSED\n");
    return 0;
}
