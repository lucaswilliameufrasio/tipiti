// tipiti-engine: desktop entry point for the engine, used for measurements and
// end-to-end tests on this machine.
//
//   tipiti-engine import <audio.wav 16k mono> <recording-dir> [segment-seconds]
//   tipiti-engine transcribe <model.gguf> <recording-dir> [--threads N] [--abort-after-blocks K]
#include <algorithm>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <sys/stat.h>
#include <chrono>

#include "tipiti_engine.h"

#define DR_WAV_IMPLEMENTATION
#include "dr_wav.h"

namespace {

volatile std::sig_atomic_t g_interrupted = 0;

struct RunState {
    int abort_after = -1;
    int blocks_done_now = 0;
    int last_done = -1;
    std::chrono::steady_clock::time_point t0;
};

void on_progress(void * user, int64_t done_ms, int64_t total_ms, int blocks_done, int blocks_total) {
    auto * st = static_cast<RunState *>(user);
    if (st->last_done >= 0 && blocks_done > st->last_done) {
        st->blocks_done_now += blocks_done - st->last_done;
    }
    st->last_done = blocks_done;
    const double secs = std::chrono::duration<double>(std::chrono::steady_clock::now() - st->t0).count();
    std::fprintf(stderr, "progresso %d/%d blocos, %.1f/%.1f min de áudio, %.1f s\n", blocks_done, blocks_total,
                 done_ms / 60000.0, total_ms / 60000.0, secs);
}

int should_abort(void * user) {
    auto * st = static_cast<RunState *>(user);
    if (g_interrupted) {
        return 1;
    }
    return st->abort_after >= 0 && st->blocks_done_now >= st->abort_after ? 1 : 0;
}

int cmd_import(int argc, char ** argv) {
    if (argc < 4) {
        std::fprintf(stderr, "uso: %s import audio.wav dir [segundos-por-arquivo]\n", argv[0]);
        return 2;
    }
    const int seg_secs = argc > 4 ? std::atoi(argv[4]) : 300;
    drwav     wav;
    if (!drwav_init_file(&wav, argv[2], nullptr)) {
        std::fprintf(stderr, "não foi possível ler %s\n", argv[2]);
        return 1;
    }
    if (wav.sampleRate != 16000 || wav.channels != 1) {
        std::fprintf(stderr, "precisa ser 16 kHz mono (é %u Hz, %u canais)\n", wav.sampleRate, wav.channels);
        drwav_uninit(&wav);
        return 1;
    }
    mkdir(argv[3], 0755);
    const drwav_uint64 per_file = static_cast<drwav_uint64>(seg_secs) * 16000;
    int16_t            buf[16000];
    int                index = 0;
    drwav_uint64       in_file = 0;
    FILE *             fp      = nullptr;
    while (true) {
        const drwav_uint64 got = drwav_read_pcm_frames_s16(&wav, 16000, buf);
        if (got == 0) {
            break;
        }
        for (drwav_uint64 i = 0; i < got;) {
            if (fp == nullptr || in_file == per_file) {
                if (fp != nullptr) {
                    std::fclose(fp);
                }
                char name[512];
                std::snprintf(name, sizeof name, "%s/mic-%04d.pcm", argv[3], index++);
                fp      = std::fopen(name, "wb");
                in_file = 0;
                if (fp == nullptr) {
                    std::fprintf(stderr, "não foi possível criar %s\n", name);
                    return 1;
                }
            }
            const drwav_uint64 n = std::min(got - i, per_file - in_file);
            std::fwrite(buf + i, 2, n, fp);
            i += n;
            in_file += n;
        }
    }
    if (fp != nullptr) {
        std::fclose(fp);
    }
    drwav_uninit(&wav);
    std::fprintf(stderr, "%d arquivo(s) em %s\n", index, argv[3]);
    return 0;
}

int cmd_transcribe(int argc, char ** argv) {
    if (argc < 4) {
        std::fprintf(stderr, "uso: %s transcribe modelo.gguf dir [--threads N] [--abort-after-blocks K]\n", argv[0]);
        return 2;
    }
    int      threads = 0;
    RunState st;
    for (int i = 4; i < argc; ++i) {
        if (std::strcmp(argv[i], "--threads") == 0 && i + 1 < argc) {
            threads = std::atoi(argv[++i]);
        } else if (std::strcmp(argv[i], "--abort-after-blocks") == 0 && i + 1 < argc) {
            st.abort_after = std::atoi(argv[++i]);
        }
    }
    std::signal(SIGINT, [](int) { g_interrupted = 1; });
    char       err[512] = { 0 };
    tp_engine * engine  = nullptr;
    const auto  t_load  = std::chrono::steady_clock::now();
    if (tp_engine_open(argv[2], threads, &engine, err, sizeof err) != TP_OK) {
        std::fprintf(stderr, "erro: %s\n", err);
        return 1;
    }
    std::fprintf(stderr, "modelo carregado em %.2f s\n",
                 std::chrono::duration<double>(std::chrono::steady_clock::now() - t_load).count());
    tp_run_options opts;
    tp_run_options_init(&opts);
    opts.on_progress  = on_progress;
    opts.should_abort = should_abort;
    opts.user_data    = &st;
    st.t0             = std::chrono::steady_clock::now();
    const tp_status rc = tp_engine_transcribe(engine, argv[3], &opts, err, sizeof err);
    tp_engine_close(engine);
    const double secs = std::chrono::duration<double>(std::chrono::steady_clock::now() - st.t0).count();
    if (rc == TP_ABORTED) {
        std::fprintf(stderr, "cancelado após %.1f s; retome com o mesmo comando\n", secs);
        return 3;
    }
    if (rc != TP_OK) {
        std::fprintf(stderr, "erro: %s\n", err);
        return 1;
    }
    std::fprintf(stderr, "concluído em %.1f s\n", secs);
    return 0;
}

}  // namespace

int main(int argc, char ** argv) {
    if (argc >= 2 && std::strcmp(argv[1], "import") == 0) {
        return cmd_import(argc, argv);
    }
    if (argc >= 2 && std::strcmp(argv[1], "transcribe") == 0) {
        return cmd_transcribe(argc, argv);
    }
    std::fprintf(stderr, "tipiti-engine %s\n  import audio.wav dir\n  transcribe modelo.gguf dir\n", tp_engine_version());
    return 2;
}
