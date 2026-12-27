/*
 * Tipiti engine: transcribes a recording directory on the device.
 *
 * The recording format is described in docs/formato-gravacao.md. In short, a
 * recording is a directory with raw PCM files `<track>-NNNN.pcm` (16 kHz,
 * mono, signed 16-bit little endian). The engine never writes to those files.
 * It writes `transcript/plan.txt` and one `transcript/block-NNNN.json` per
 * finished block, each through a temporary file and a rename, so a crash or a
 * cancel loses at most the block being decoded and never the audio.
 *
 * Thread model: one engine per thread. tp_engine_transcribe blocks; the abort
 * callback can be flipped from another thread through user data.
 */
#ifndef TIPITI_ENGINE_H
#define TIPITI_ENGINE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    TP_OK          = 0,
    TP_ABORTED     = 1,
    TP_ERR_MODEL   = 2,
    TP_ERR_AUDIO   = 3,
    TP_ERR_IO      = 4,
    TP_ERR_ENGINE  = 5,
    TP_ERR_ARG     = 6,
} tp_status;

typedef struct tp_engine tp_engine;

typedef void (*tp_progress_cb)(void * user_data, int64_t done_ms, int64_t total_ms, int blocks_done, int blocks_total);
typedef int (*tp_abort_cb)(void * user_data); /* non-zero aborts */

typedef struct {
    const char *   track;       /* "mic" by default; others write to transcript-<track>/ */
    const char *   language;    /* "pt" by default; NULL keeps "pt" */
    int            block_ms;    /* target block length; 0 = 60000 */
    tp_progress_cb on_progress; /* optional */
    tp_abort_cb    should_abort; /* optional */
    void *         user_data;
} tp_run_options;

void tp_run_options_init(tp_run_options * opts);

/* Loads the GGUF model. n_threads 0 lets the runtime choose. */
tp_status tp_engine_open(const char * model_path, int n_threads, tp_engine ** out, char * err, size_t err_len);
void      tp_engine_close(tp_engine * engine);

/*
 * Transcribes every block that has no block file yet. Returns TP_OK when all
 * blocks are done, TP_ABORTED when should_abort fired (finished blocks stay on
 * disk and the next call resumes after them).
 */
tp_status tp_engine_transcribe(tp_engine * engine, const char * recording_dir, const tp_run_options * opts, char * err,
                               size_t err_len);

const char * tp_engine_version(void);

#ifdef __cplusplus
}
#endif

#endif
