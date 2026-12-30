/* TinyTiro shared core C ABI (for the Swift/AppKit macOS shell and others).
 * All char* results are heap allocations owned by the caller: free them with
 * tt_free(). JSON shape is stable within schema 1; see core/src/c_api.rs.
 */
#ifndef TINYTIRO_CORE_H
#define TINYTIRO_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct TtCore TtCore;

typedef void (*TtProgressFn)(void *user, const char *pack_id, uint64_t done, uint64_t total);

/* Initialize the core. data_dir_override may be NULL to use TINYTIRO_DATA_DIR
 * or the per-OS default (macOS: ~/Library/Application Support/TinyTiro). */
TtCore *tt_init(const char *data_dir_override);
/* Same, with an explicit manifest.json path (tests/dev fixtures). */
TtCore *tt_init_with_manifest(const char *data_dir_override, const char *manifest_path);
void tt_shutdown(TtCore *core);
void tt_free(char *ptr);
const char *tt_version(void);

/* Catalogue: manifest + curated languages + live pack/shared statuses. */
char *tt_catalog_json(TtCore *core);
/* Config + active language entries + current language. */
char *tt_state_json(TtCore *core);
/* codes_json is a JSON array of exact language codes, e.g. ["en","fr"]. */
char *tt_set_active(TtCore *core, const char *codes_json);
char *tt_set_current(TtCore *core, const char *code);
char *tt_cycle_next(TtCore *core);
/* Partial config update: sounds, launch_at_login, hotkey_toggle, hotkey_next,
 * active, current. */
char *tt_update_config(TtCore *core, const char *patch_json);
char *tt_pack_status(TtCore *core, const char *pack_id);

/* Eagerly swap a warm engine to the pack for `code`; lazy if none is loaded.
 * Used after the debounced language-cycle sync. */
char *tt_prepare_language(TtCore *core, const char *code);

/* Transcribe 16 kHz mono float samples with one explicit language code.
 * Returns {"status":"ok","text":...} | {"status":"nospeech"} |
 * {"status":"error","error":...}. Never logs/writes transcript text. */
char *tt_transcribe(TtCore *core, const float *pcm, size_t n, const char *lang);

/* Setup-only calibration. Loads tinylid on demand and frees it afterwards.
 * Returns {"ok":true,"candidates":[{code,group,pack,p,...}],"sure":bool}. */
char *tt_calibrate(TtCore *core, const float *pcm, size_t n);

/* Synchronous pack/shared installers (call from a worker thread). progress may
 * be NULL. cancel_flag points to an int; non-zero cancels and cleans partials. */
char *tt_install_pack(TtCore *core, const char *pack_id, int with_shared,
                      TtProgressFn progress, void *user, const int *cancel_flag);
char *tt_install_shared(TtCore *core, const char *shared_id,
                        TtProgressFn progress, void *user, const int *cancel_flag);
char *tt_remove_pack(TtCore *core, const char *pack_id);

#ifdef __cplusplus
}
#endif
#endif
