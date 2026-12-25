#include "plan.hpp"

#include <fcntl.h>
#include <unistd.h>

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <limits>
#include <sys/stat.h>

namespace tipiti {

std::vector<Block> plan_blocks(const std::vector<float> & e, int64_t total_samples, const PlanParams & p) {
    std::vector<Block> blocks;
    if (total_samples <= 0) {
        return blocks;
    }
    const int64_t n_frames = static_cast<int64_t>(e.size());
    int64_t       start    = 0;  // in samples
    while (true) {
        const int64_t start_frame = start / kFrameSamples;
        const int64_t remaining   = n_frames - start_frame;
        if (remaining <= p.target_frames + p.min_tail_frames) {
            blocks.push_back({ start, total_samples });
            break;
        }
        const int64_t target = start_frame + p.target_frames;
        const int64_t lo     = std::max(start_frame + p.window_frames, target - p.search_frames);
        // Sliding sum over the window; pick the smallest, latest on ties so
        // blocks stay close to the target length.
        double  best     = std::numeric_limits<double>::infinity();
        int64_t best_mid = target;
        double  sum      = 0.0;
        for (int64_t f = lo; f < lo + p.window_frames; ++f) {
            sum += e[f];
        }
        for (int64_t w = lo;; ++w) {
            if (sum <= best) {
                best     = sum;
                best_mid = w + p.window_frames / 2;
            }
            if (w + p.window_frames >= target) {
                break;
            }
            sum += e[w + p.window_frames] - e[w];
        }
        const int64_t cut = best_mid * kFrameSamples;
        blocks.push_back({ start, cut });
        start = cut;
    }
    return blocks;
}

std::string plan_to_text(const std::vector<Block> & blocks, int64_t total_samples) {
    std::string out = "tipiti-plan 1\nsamples " + std::to_string(total_samples) + "\n";
    for (const auto & b : blocks) {
        out += std::to_string(b.start) + " " + std::to_string(b.end) + "\n";
    }
    return out;
}

std::vector<std::string> list_segments(const std::string & dir, const std::string & track) {
    std::vector<std::string> out;
    for (int i = 0; i < 100000; ++i) {
        char name[64];
        std::snprintf(name, sizeof name, "%s-%04d.pcm", track.c_str(), i);
        std::string path = dir + "/" + name;
        struct stat st {};
        if (stat(path.c_str(), &st) != 0 || !S_ISREG(st.st_mode)) {
            break;
        }
        out.push_back(path);
    }
    return out;
}

bool SegmentReader::open(const std::vector<std::string> & paths, std::string & err) {
    files_.clear();
    total_ = 0;
    for (const auto & path : paths) {
        struct stat st {};
        if (stat(path.c_str(), &st) != 0) {
            err = "não foi possível ler " + path;
            return false;
        }
        const int64_t count = static_cast<int64_t>(st.st_size) / kBytesPerSample;
        files_.push_back({ path, total_, count });
        total_ += count;
    }
    return true;
}

bool SegmentReader::frame_energies(std::vector<float> & out, std::string & err) const {
    out.clear();
    out.reserve(static_cast<size_t>(total_ / kFrameSamples + 1));
    std::vector<int16_t> buf(kFrameSamples * 1024);
    double  acc       = 0.0;
    int64_t in_frame  = 0;
    for (const auto & f : files_) {
        FILE * fp = std::fopen(f.path.c_str(), "rb");
        if (fp == nullptr) {
            err = "não foi possível abrir " + f.path;
            return false;
        }
        int64_t left = f.count;
        while (left > 0) {
            const size_t want = static_cast<size_t>(std::min<int64_t>(left, static_cast<int64_t>(buf.size())));
            const size_t got  = std::fread(buf.data(), kBytesPerSample, want, fp);
            if (got == 0) {
                break;
            }
            for (size_t i = 0; i < got; ++i) {
                const double s = buf[i] / 32768.0;
                acc += s * s;
                if (++in_frame == kFrameSamples) {
                    out.push_back(static_cast<float>(acc / kFrameSamples));
                    acc      = 0.0;
                    in_frame = 0;
                }
            }
            left -= static_cast<int64_t>(got);
        }
        std::fclose(fp);
    }
    if (in_frame > 0) {
        out.push_back(static_cast<float>(acc / in_frame));
    }
    return true;
}

bool SegmentReader::read(int64_t start, int64_t end, std::vector<float> & out, std::string & err) const {
    out.clear();
    if (start < 0 || end > total_ || start >= end) {
        err = "intervalo de áudio inválido";
        return false;
    }
    out.reserve(static_cast<size_t>(end - start));
    std::vector<int16_t> buf(65536);
    for (const auto & f : files_) {
        const int64_t f_end = f.first + f.count;
        if (f_end <= start || f.first >= end) {
            continue;
        }
        const int64_t from = std::max(start, f.first) - f.first;
        const int64_t to   = std::min(end, f_end) - f.first;
        FILE *        fp   = std::fopen(f.path.c_str(), "rb");
        if (fp == nullptr || std::fseek(fp, static_cast<long>(from * kBytesPerSample), SEEK_SET) != 0) {
            if (fp != nullptr) {
                std::fclose(fp);
            }
            err = "não foi possível ler " + f.path;
            return false;
        }
        int64_t left = to - from;
        while (left > 0) {
            const size_t want = static_cast<size_t>(std::min<int64_t>(left, static_cast<int64_t>(buf.size())));
            const size_t got  = std::fread(buf.data(), kBytesPerSample, want, fp);
            if (got == 0) {
                break;
            }
            for (size_t i = 0; i < got; ++i) {
                out.push_back(buf[i] / 32768.0f);
            }
            left -= static_cast<int64_t>(got);
        }
        std::fclose(fp);
        if (left != 0) {
            err = "arquivo de áudio encurtou durante a leitura: " + f.path;
            return false;
        }
    }
    return true;
}

std::string json_escape(const std::string & s) {
    std::string out;
    out.reserve(s.size() + 2);
    for (unsigned char c : s) {
        switch (c) {
            case '"': out += "\\\""; break;
            case '\\': out += "\\\\"; break;
            case '\n': out += "\\n"; break;
            case '\r': out += "\\r"; break;
            case '\t': out += "\\t"; break;
            default:
                if (c < 0x20) {
                    char tmp[8];
                    std::snprintf(tmp, sizeof tmp, "\\u%04x", c);
                    out += tmp;
                } else {
                    out += static_cast<char>(c);
                }
        }
    }
    return out;
}

bool write_atomic(const std::string & path, const std::string & content, std::string & err) {
    const std::string tmp = path + ".tmp";
    const int         fd  = ::open(tmp.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) {
        err = "não foi possível criar " + tmp;
        return false;
    }
    size_t off = 0;
    while (off < content.size()) {
        const ssize_t n = ::write(fd, content.data() + off, content.size() - off);
        if (n <= 0) {
            ::close(fd);
            err = "falha ao escrever " + tmp + " (disco cheio?)";
            return false;
        }
        off += static_cast<size_t>(n);
    }
    if (::fsync(fd) != 0 || ::close(fd) != 0) {
        err = "falha ao gravar " + tmp;
        return false;
    }
    if (std::rename(tmp.c_str(), path.c_str()) != 0) {
        err = "falha ao renomear " + tmp;
        return false;
    }
    return true;
}

}  // namespace tipiti
