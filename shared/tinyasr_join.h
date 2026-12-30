/* Shared word-joining rule for tinyasr file-API output.
 *
 * Both tinyasr-cli and TinyTiro.app call this function so the transcript text is
 * identical everywhere:
 *   - words are concatenated in order;
 *   - a single space is inserted before a word unless it is the first word or
 *     the word object carries "join": true;
 *   - tinypar line/paragraph markers are words with text "\n" or "\n\n" and
 *     "join": true, and the first word after them also carries "join": true,
 *     so newlines are preserved without spaces around them.
 *
 * Input is a JSON array of tinyasr word objects:
 *   [{"text":"Hello,","start":0.52,"end":0.90},{"text":"world","start":...}]
 * Unknown fields are skipped. Output is a freshly allocated UTF-8 string,
 * NUL-terminated, with *out_len set to the byte length (excluding the NUL).
 * Returns NULL on error and writes a reason to err (when err != NULL).
 * Free the result with tinytiro_free().
 */
#ifndef TINYASR_JOIN_H
#define TINYASR_JOIN_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

char *tinytiro_join_words_json(const char *json, size_t json_len, size_t *out_len,
                              char *err, size_t err_len);
void tinytiro_free(void *ptr);

#ifdef __cplusplus
}
#endif

#endif
