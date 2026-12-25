// Unit tests for the planner and segment reader. No framework: each check
// prints the failing line and the run exits non-zero.
#include <unistd.h>

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include "plan.hpp"

using namespace tipiti;

static int g_failures = 0;
#define CHECK(cond)                                                       \
    do {                                                                  \
        if (!(cond)) {                                                    \
            std::fprintf(stderr, "%s:%d: falhou: %s\n", __FILE__, __LINE__, #cond); \
            ++g_failures;                                                 \
        }                                                                 \
    } while (0)

static std::vector<float> loud(int64_t frames) {
    return std::vector<float>(static_cast<size_t>(frames), 0.1f);
}

static void test_short_audio_is_one_block() {
    auto e      = loud(3000);
    auto blocks = plan_blocks(e, 3000 * kFrameSamples, PlanParams{});
    CHECK(blocks.size() == 1);
    CHECK(blocks[0].start == 0 && blocks[0].end == 3000 * kFrameSamples);
}

static void test_cut_lands_in_quiet_window() {
    auto e = loud(20000);
    // A pause at frames 5500..5520 (55 s), inside the search span 52..60 s.
    for (int f = 5500; f < 5520; ++f) {
        e[f] = 0.0f;
    }
    auto blocks = plan_blocks(e, 20000 * kFrameSamples, PlanParams{});
    CHECK(blocks.size() >= 2);
    const int64_t cut_frame = blocks[0].end / kFrameSamples;
    CHECK(cut_frame >= 5500 && cut_frame < 5520);
}

static void test_blocks_cover_everything_without_gaps() {
    std::vector<float> e(54321);
    for (size_t i = 0; i < e.size(); ++i) {
        e[i] = 0.05f + 0.05f * std::sin(static_cast<float>(i) * 0.37f);
    }
    const int64_t total  = 54321 * kFrameSamples - 37;  // ends mid-frame
    auto          blocks = plan_blocks(e, total, PlanParams{});
    CHECK(!blocks.empty());
    CHECK(blocks.front().start == 0);
    CHECK(blocks.back().end == total);
    for (size_t i = 1; i < blocks.size(); ++i) {
        CHECK(blocks[i].start == blocks[i - 1].end);
    }
    for (size_t i = 0; i < blocks.size(); ++i) {
        const int64_t len = (blocks[i].end - blocks[i].start) / kFrameSamples;
        CHECK(len <= 6000 + 500);  // target + tail allowance
        if (i + 1 < blocks.size()) {
            CHECK(len >= 6000 - 800);  // a cut never lands before the search span
        } else {
            CHECK(len >= 500);  // the last block is at least the minimum tail
        }
    }
}

static void test_short_tail_joins_previous() {
    auto e      = loud(6300);  // 63 s: 3 s tail < 5 s minimum
    auto blocks = plan_blocks(e, 6300 * kFrameSamples, PlanParams{});
    CHECK(blocks.size() == 1);
}

static void test_plan_text_is_stable() {
    auto e = loud(13000);
    auto a = plan_to_text(plan_blocks(e, 13000 * kFrameSamples, PlanParams{}), 13000 * kFrameSamples);
    auto b = plan_to_text(plan_blocks(e, 13000 * kFrameSamples, PlanParams{}), 13000 * kFrameSamples);
    CHECK(a == b);
    CHECK(a.rfind("tipiti-plan 1\n", 0) == 0);
}

static void test_segment_reader_spans_files_and_ignores_odd_byte() {
    char tmpl[] = "/tmp/tipiti-test-XXXXXX";
    const char * dir = mkdtemp(tmpl);
    CHECK(dir != nullptr);
    const std::string d = dir;
    // mic-0000: samples 0..99, mic-0001: 100..149 plus one stray byte.
    for (int f = 0; f < 2; ++f) {
        const std::string p  = d + "/mic-000" + std::to_string(f) + ".pcm";
        FILE *            fp = std::fopen(p.c_str(), "wb");
        const int         n  = f == 0 ? 100 : 50;
        for (int i = 0; i < n; ++i) {
            const int16_t s = static_cast<int16_t>((f * 100 + i) * 10);
            std::fwrite(&s, 2, 1, fp);
        }
        if (f == 1) {
            std::fputc(0x7f, fp);
        }
        std::fclose(fp);
    }
    // A file after a gap is not part of the recording.
    std::fclose(std::fopen((d + "/mic-0003.pcm").c_str(), "wb"));

    auto paths = list_segments(d, "mic");
    CHECK(paths.size() == 2);
    SegmentReader r;
    std::string   err;
    CHECK(r.open(paths, err));
    CHECK(r.total_samples() == 150);
    std::vector<float> out;
    CHECK(r.read(95, 105, out, err));
    CHECK(out.size() == 10);
    CHECK(std::fabs(out[0] - 950 / 32768.0f) < 1e-6f);
    CHECK(std::fabs(out[9] - 1040 / 32768.0f) < 1e-6f);
    std::vector<float> energy;
    CHECK(r.frame_energies(energy, err));
    CHECK(energy.size() == 1);  // 150 samples < one 160-sample frame
    CHECK(!r.read(140, 151, out, err));

    std::string content;
    CHECK(write_atomic(d + "/x.json", "{\"a\":1}", err));
    FILE * fp = std::fopen((d + "/x.json").c_str(), "rb");
    char   buf[16] = { 0 };
    CHECK(fp != nullptr && std::fread(buf, 1, sizeof buf - 1, fp) == 7);
    std::fclose(fp);
    CHECK(std::string(buf) == "{\"a\":1}");
    std::system(("rm -rf '" + d + "'").c_str());
}

static void test_json_escape() {
    CHECK(json_escape("a\"b\\c\nd") == "a\\\"b\\\\c\\nd");
    CHECK(json_escape(std::string("\x01", 1)) == "\\u0001");
    CHECK(json_escape("ação") == "ação");
}

int main() {
    test_short_audio_is_one_block();
    test_cut_lands_in_quiet_window();
    test_blocks_cover_everything_without_gaps();
    test_short_tail_joins_previous();
    test_plan_text_is_stable();
    test_segment_reader_spans_files_and_ignores_odd_byte();
    test_json_escape();
    if (g_failures == 0) {
        std::printf("test_plan: ok\n");
    }
    return g_failures == 0 ? 0 : 1;
}
