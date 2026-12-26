#ifndef LOCAL_INTELLIGENCE_H
#define LOCAL_INTELLIGENCE_H
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* UTF-8 bytes are borrowed during the synchronous callback. Return zero to cancel. */
typedef int (*li_listener)(const unsigned char *bytes, size_t length, void *context);

/* Input is NUL-terminated UTF-8 JSON. A NULL listener disables streaming.
 * Supply a writable output pointer. Zero means success (JSON), nonzero means
 * failure (plain text). Both results belong to the caller. Release with li_free. */
int li_execute(const char *request, li_listener listener, void *context, char **output);
void li_free(char *output);

#ifdef __cplusplus
}
#endif
#endif
