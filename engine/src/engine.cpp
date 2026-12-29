#include "tipiti_engine.h"

#include <sys/stat.h>

#include <algorithm>
#include <cerrno>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "plan.hpp"
#include "transcribe.h"

#define TIPITI_ENGINE_VERSION "0.1.1"

struct tp_engine {
    transcribe_session * session = nullptr;
    std::string          model_path;
    int                  n_threads = 0;
};

namespace {

void set_err(char * err, size_t len, const std::string & msg) {
    if (err != nullptr && len > 0) {
        std::snprintf(err, len, "%s", msg.c_str());
    }
}

transcribe_status open_session(const std::string & path, int n_threads, transcribe_backend_request backend,
                               transcribe_session ** out) {
    transcribe_session_params sp;
    transcribe_session_params_init(&sp);
    sp.n_threads = n_threads;
    transcribe_model_load_params lp;
    transcribe_model_load_params_init(&lp);
    lp.backend = backend;
    try {
        return transcribe_open(path.c_str(), &lp, &sp, out);
    } catch (...) {  // graphics drivers throw
        return TRANSCRIBE_ERR_BACKEND;
    }
}

transcribe_status run(transcribe_session * session, const std::vector<float> & pcm, const transcribe_run_params * rp) {
    try {
        return transcribe_run(session, pcm.data(), static_cast<int>(pcm.size()), rp);
    } catch (...) {
        return TRANSCRIBE_ERR_BACKEND;
    }
}

/* The graphics card failed (no memory left, driver gone): goes on without it.
 * False when the processor was already the one in use. */
bool move_to_cpu(tp_engine * e) {
    if (std::strcmp(transcribe_model_backend(transcribe_get_model(e->session)), "cpu") == 0) {
        return false;
    }
    transcribe_session * session = nullptr;
    if (open_session(e->model_path, e->n_threads, TRANSCRIBE_BACKEND_CPU, &session) != TRANSCRIBE_OK) {
        return false;
    }
    std::fprintf(stderr, "tipiti: a placa de vídeo falhou; continuando no processador\n");
    transcribe_close(e->session);
    e->session = session;
    return true;
}

bool file_exists(const std::string & path) {
    struct stat st {};
    return stat(path.c_str(), &st) == 0;
}

bool read_file(const std::string & path, std::string & out) {
    std::ifstream in(path, std::ios::binary);
    if (!in) {
        return false;
    }
    std::ostringstream ss;
    ss << in.rdbuf();
    out = ss.str();
    return true;
}

bool ensure_dir(const std::string & path) {
    if (mkdir(path.c_str(), 0755) == 0) {
        return true;
    }
    return errno == EEXIST;
}

std::string block_name(int index) {
    char name[32];
    std::snprintf(name, sizeof name, "block-%04d.json", index);
    return name;
}

int64_t ms_of(int64_t samples) {
    return samples * 1000 / tipiti::kSampleRate;
}

struct AbortCtx {
    const tp_run_options * opts;
};

bool abort_trampoline(void * user) {
    const auto * ctx = static_cast<const AbortCtx *>(user);
    return ctx->opts->should_abort != nullptr && ctx->opts->should_abort(ctx->opts->user_data) != 0;
}

// True when every frame of [t0, t1] ms is digital silence. No microphone gives
// that; it means a muted track or a computer that was playing nothing.
bool is_silent(const std::vector<float> & energy, int64_t t0_ms, int64_t t1_ms) {
    const size_t first = static_cast<size_t>(std::max<int64_t>(0, t0_ms) / 10);
    const size_t last  = std::min(energy.size(), static_cast<size_t>(std::max<int64_t>(0, t1_ms) / 10 + 1));
    for (size_t f = first; f < last; ++f) {
        if (energy[f] > 1e-9f) {
            return false;
        }
    }
    return first < last;
}

// Collects the session result into the block JSON, shifting times by offset.
// The model sometimes makes up a phrase over silence: those words are dropped.
std::string block_json(transcribe_session * s, const std::vector<float> & energy, int index, int64_t start_ms, int64_t end_ms,
                       const char * status) {
    using tipiti::json_escape;
    std::string all_text;
    bool        any_dropped = false;
    std::string segments;
    const int   n_seg = transcribe_n_segments(s);
    for (int i = 0; i < n_seg; ++i) {
        transcribe_segment seg;
        transcribe_segment_init(&seg);
        if (transcribe_get_segment(s, i, &seg) != TRANSCRIBE_OK) {
            continue;
        }
        std::string text = seg.text != nullptr ? seg.text : "";
        std::string kept;
        std::string words;
        int         dropped = 0;
        for (int w = 0; w < seg.n_words; ++w) {
            transcribe_word word;
            transcribe_word_init(&word);
            if (transcribe_get_word(s, seg.first_word + w, &word) != TRANSCRIBE_OK) {
                continue;
            }
            const std::string word_text = word.text != nullptr ? word.text : "";
            if (is_silent(energy, word.t0_ms + start_ms, word.t1_ms + start_ms)) {
                ++dropped;
                continue;
            }
            if (!words.empty()) {
                words += ",";
            }
            words += "[" + std::to_string(word.t0_ms + start_ms) + "," + std::to_string(word.t1_ms + start_ms) + ",\"" +
                     json_escape(word_text) + "\"]";
            const size_t begin = word_text.find_first_not_of(' ');
            if (begin != std::string::npos) {
                kept += (kept.empty() ? "" : " ") + word_text.substr(begin);
            }
        }
        if (dropped > 0) {
            text = kept;
        } else if (seg.n_words == 0 && is_silent(energy, seg.t0_ms + start_ms, seg.t1_ms + start_ms)) {
            text.clear();
        }
        if (dropped > 0 && words.empty()) {
            continue;
        }
        if (!segments.empty()) {
            segments += ",";
        }
        segments += "{\"t0\":" + std::to_string(seg.t0_ms + start_ms) + ",\"t1\":" + std::to_string(seg.t1_ms + start_ms) +
                    ",\"text\":\"" + json_escape(text) + "\",\"words\":[" + words + "]}";
        all_text += (all_text.empty() || text.empty() ? "" : " ") + text;
        any_dropped = any_dropped || dropped > 0;
    }
    if (!any_dropped) {
        all_text = transcribe_full_text(s);
    }
    return "{\"version\":1,\"index\":" + std::to_string(index) + ",\"startMs\":" + std::to_string(start_ms) +
           ",\"endMs\":" + std::to_string(end_ms) + ",\"status\":\"" + status + "\",\"text\":\"" + json_escape(all_text) +
           "\",\"segments\":[" + segments + "]}\n";
}

std::string empty_block_json(int index, int64_t start_ms, int64_t end_ms) {
    return "{\"version\":1,\"index\":" + std::to_string(index) + ",\"startMs\":" + std::to_string(start_ms) +
           ",\"endMs\":" + std::to_string(end_ms) + ",\"status\":\"silence\",\"text\":\"\",\"segments\":[]}\n";
}

}  // namespace

extern "C" {

void tp_run_options_init(tp_run_options * o) {
    std::memset(o, 0, sizeof *o);
    o->track    = "mic";
    o->language = "pt";
    o->block_ms = 60000;
}

const char * tp_engine_version(void) {
    return TIPITI_ENGINE_VERSION;
}

tp_status tp_engine_open(const char * model_path, int n_threads, tp_engine ** out, char * err, size_t err_len) {
    if (model_path == nullptr || out == nullptr) {
        set_err(err, err_len, "argumento nulo");
        return TP_ERR_ARG;
    }
    *out = nullptr;
    if (!file_exists(model_path)) {
        set_err(err, err_len, std::string("modelo não encontrado: ") + model_path);
        return TP_ERR_MODEL;
    }
    transcribe_session * session = nullptr;
    transcribe_status    st      = open_session(model_path, n_threads, TRANSCRIBE_BACKEND_AUTO, &session);
    if (st != TRANSCRIBE_OK) {
        // The graphics card may be out of memory; the processor may still do.
        st = open_session(model_path, n_threads, TRANSCRIBE_BACKEND_CPU, &session);
    }
    if (st != TRANSCRIBE_OK) {
        set_err(err, err_len, std::string("falha ao carregar o modelo: ") + transcribe_status_string(st));
        return TP_ERR_MODEL;
    }
    auto * e       = new tp_engine();
    e->session     = session;
    e->model_path  = model_path;
    e->n_threads   = n_threads;
    *out           = e;
    return TP_OK;
}

void tp_engine_close(tp_engine * e) {
    if (e == nullptr) {
        return;
    }
    if (e->session != nullptr) {
        transcribe_close(e->session);
    }
    delete e;
}

tp_status tp_engine_transcribe(tp_engine * e, const char * recording_dir, const tp_run_options * user_opts, char * err,
                               size_t err_len) {
    if (e == nullptr || recording_dir == nullptr) {
        set_err(err, err_len, "argumento nulo");
        return TP_ERR_ARG;
    }
    tp_run_options opts;
    tp_run_options_init(&opts);
    if (user_opts != nullptr) {
        opts = *user_opts;
        if (opts.track == nullptr) {
            opts.track = "mic";
        }
        if (opts.language == nullptr) {
            opts.language = "pt";
        }
        if (opts.block_ms <= 0) {
            opts.block_ms = 60000;
        }
    }

    const std::string dir = recording_dir;
    std::string       msg;

    tipiti::SegmentReader reader;
    if (!reader.open(tipiti::list_segments(dir, opts.track), msg)) {
        set_err(err, err_len, msg);
        return TP_ERR_AUDIO;
    }
    if (reader.total_samples() == 0) {
        set_err(err, err_len, "a gravação não tem áudio");
        return TP_ERR_AUDIO;
    }

    std::vector<float> energy;
    if (!reader.frame_energies(energy, msg)) {
        set_err(err, err_len, msg);
        return TP_ERR_AUDIO;
    }
    tipiti::PlanParams pp;
    pp.target_frames = opts.block_ms / 10;
    pp.search_frames = std::min<int64_t>(800, pp.target_frames / 4);
    const auto        blocks    = tipiti::plan_blocks(energy, reader.total_samples(), pp);
    const std::string plan_text = tipiti::plan_to_text(blocks, reader.total_samples());

    // "mic" keeps the original folder; any other track gets its own.
    const std::string track   = opts.track;
    const std::string out_dir = dir + "/transcript" + (track == "mic" ? "" : "-" + track);
    if (!ensure_dir(out_dir)) {
        set_err(err, err_len, "não foi possível criar " + out_dir);
        return TP_ERR_IO;
    }
    const std::string plan_path = out_dir + "/plan.txt";
    std::string       stored;
    if (read_file(plan_path, stored) && stored != plan_text) {
        // The audio changed since the last run (it should not after stop).
        // Old blocks belong to another plan: drop them so nothing is mixed.
        for (int i = 0; i < 100000; ++i) {
            const std::string p = out_dir + "/" + block_name(i);
            if (!file_exists(p)) {
                break;
            }
            std::remove(p.c_str());
        }
        stored.clear();
    }
    if (stored.empty() && !tipiti::write_atomic(plan_path, plan_text, msg)) {
        set_err(err, err_len, msg);
        return TP_ERR_IO;
    }
    const std::string engine_json = std::string("{\"engine\":\"tipiti ") + TIPITI_ENGINE_VERSION +
                                    "\",\"runtime\":\"transcribe.cpp " + transcribe_version() + "\",\"language\":\"" +
                                    tipiti::json_escape(opts.language) + "\",\"style\":\"clean\"}\n";
    tipiti::write_atomic(out_dir + "/engine.json", engine_json, msg);

    const int64_t total_ms = ms_of(reader.total_samples());
    const int     n_blocks = static_cast<int>(blocks.size());
    int           done     = 0;
    int64_t       done_ms  = 0;
    for (int i = 0; i < n_blocks; ++i) {
        if (file_exists(out_dir + "/" + block_name(i))) {
            ++done;
            done_ms += ms_of(blocks[i].end - blocks[i].start);
        }
    }
    if (opts.on_progress != nullptr) {
        opts.on_progress(opts.user_data, done_ms, total_ms, done, n_blocks);
    }

    AbortCtx ctx{ &opts };
    transcribe_set_abort_callback(e->session, abort_trampoline, &ctx);

    transcribe_run_params rp;
    transcribe_run_params_init(&rp);
    rp.language         = opts.language;
    rp.timestamps       = TRANSCRIBE_TIMESTAMPS_WORD;
    rp.transcript_style = TRANSCRIBE_TRANSCRIPT_STYLE_CLEAN;

    std::vector<float> pcm;
    tp_status          result = TP_OK;
    for (int i = 0; i < n_blocks; ++i) {
        const std::string path = out_dir + "/" + block_name(i);
        if (file_exists(path)) {
            continue;
        }
        if (abort_trampoline(&ctx)) {
            result = TP_ABORTED;
            break;
        }
        const auto &  b        = blocks[i];
        const int64_t start_ms = ms_of(b.start);
        const int64_t end_ms   = ms_of(b.end);

        // Skip pure digital silence (e.g. a muted mic): nothing to decode.
        bool         silent = true;
        const size_t f0     = static_cast<size_t>(b.start / tipiti::kFrameSamples);
        const size_t f1     = std::min(energy.size(), static_cast<size_t>((b.end + tipiti::kFrameSamples - 1) / tipiti::kFrameSamples));
        for (size_t f = f0; f < f1; ++f) {
            if (energy[f] > 1e-9f) {
                silent = false;
                break;
            }
        }

        std::string json;
        if (silent) {
            json = empty_block_json(i, start_ms, end_ms);
        } else {
            if (!reader.read(b.start, b.end, pcm, msg)) {
                set_err(err, err_len, msg);
                result = TP_ERR_AUDIO;
                break;
            }
            transcribe_status st = run(e->session, pcm, &rp);
            if (st != TRANSCRIBE_OK && st != TRANSCRIBE_ERR_ABORTED && st != TRANSCRIBE_ERR_OUTPUT_TRUNCATED &&
                move_to_cpu(e)) {
                transcribe_set_abort_callback(e->session, abort_trampoline, &ctx);
                st = run(e->session, pcm, &rp);
            }
            if (st == TRANSCRIBE_ERR_ABORTED) {
                result = TP_ABORTED;
                break;
            }
            if (st == TRANSCRIBE_OK) {
                json = block_json(e->session, energy, i, start_ms, end_ms, "ok");
            } else if (st == TRANSCRIBE_ERR_OUTPUT_TRUNCATED) {
                json = block_json(e->session, energy, i, start_ms, end_ms, "truncated");
            } else {
                set_err(err, err_len, std::string("falha na transcrição do bloco ") + std::to_string(i) + ": " +
                                          transcribe_status_string(st));
                result = TP_ERR_ENGINE;
                break;
            }
        }
        if (!tipiti::write_atomic(path, json, msg)) {
            set_err(err, err_len, msg);
            result = TP_ERR_IO;
            break;
        }
        ++done;
        done_ms += end_ms - start_ms;
        if (opts.on_progress != nullptr) {
            opts.on_progress(opts.user_data, done_ms, total_ms, done, n_blocks);
        }
    }
    transcribe_set_abort_callback(e->session, nullptr, nullptr);
    return result;
}

}  // extern "C"
