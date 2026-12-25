// Pure audio helpers: block planning and PCM segment handling. Kept free of
// the speech engine so they are unit tested on their own.
//
// Memory: a 90-minute recording is ~172 MB of 16-bit PCM. The engine never
// loads it whole. Planning streams the files once into one energy value per
// 10 ms frame (~2 MB for 90 minutes) and each block is read on its own.
#pragma once

#include <cstdint>
#include <string>
#include <vector>

namespace tipiti {

constexpr int     kSampleRate     = 16000;
constexpr int64_t kFrameSamples   = 160;  // 10 ms
constexpr int     kBytesPerSample = 2;

struct Block {
    int64_t start;  // first sample, inclusive
    int64_t end;    // last sample, exclusive
};

struct PlanParams {
    int64_t target_frames   = 6000;  // 60 s
    int64_t search_frames   = 800;   // look for the cut in the last 8 s
    int64_t window_frames   = 10;    // 100 ms quiet window
    int64_t min_tail_frames = 500;   // a tail under 5 s joins the previous block
};

// Splits the signal described by per-frame energies into blocks of about
// target_frames. Each cut lands in the middle of the quietest window inside
// the search span before the target, so it falls in a pause rather than in
// a word. total_samples may end mid-frame; the last block ends there.
std::vector<Block> plan_blocks(const std::vector<float> & frame_energy, int64_t total_samples, const PlanParams & p);

// Text form of a plan. Resume compares it with the stored plan, so a changed
// recording never mixes blocks from two different plans.
std::string plan_to_text(const std::vector<Block> & blocks, int64_t total_samples);

// `<track>-NNNN.pcm` in dir, in order, starting at 0000. A gap ends the list.
std::vector<std::string> list_segments(const std::string & dir, const std::string & track);

// Concatenated view over the segment files.
class SegmentReader {
  public:
    bool open(const std::vector<std::string> & paths, std::string & err);
    int64_t total_samples() const { return total_; }
    // Mean square of each 10 ms frame, streamed from disk.
    bool frame_energies(std::vector<float> & out, std::string & err) const;
    // Samples [start, end) as float in [-1, 1].
    bool read(int64_t start, int64_t end, std::vector<float> & out, std::string & err) const;

  private:
    struct File {
        std::string path;
        int64_t     first;  // first sample index of this file
        int64_t     count;  // whole samples (an odd trailing byte is ignored)
    };
    std::vector<File> files_;
    int64_t           total_ = 0;
};

std::string json_escape(const std::string & s);

// Writes content to path through `path.tmp`, fsync and rename.
bool write_atomic(const std::string & path, const std::string & content, std::string & err);

}  // namespace tipiti
