// A thin C interface over libsidplayfp and its reSIDfp builder, so the Rust
// side never touches C++ classes. One `ns_player` owns one engine, one
// builder and the loaded tune; it is used from one thread at a time.
//
// Two library generations are supported:
//  - 2.2 to 2.14: sidplayfp::play(short*, count) fills a mixed buffer and
//    fastForward() speeds up seeking (Ubuntu 24.04 ships 2.6).
//  - 2.15 and 3.x: play(cycles) runs the emulation, mix() mixes the chips
//    (Debian 13 ships 2.12, Arch and Void ship 3.1). The old call and
//    fastForward() are gone in 3.0, so seeking just runs the emulation.
//
// Register state comes from sidplayfp::getSidStatus (2.2 and newer): the
// last value the tune wrote to each of the 32 registers of each chip.
// NIRUSID decodes the voices from that; see src/voices.rs.
#include <sidplayfp/sidplayfp.h>
#include <sidplayfp/SidConfig.h>
#include <sidplayfp/SidInfo.h>
#include <sidplayfp/SidTune.h>
#include <sidplayfp/SidTuneInfo.h>
// reSIDfp is the emulation NIRUSID wants. Since 3.0 libsidplayfp builds it
// only against the separate libresidfp, and a distribution may leave it out
// (Void's 3.1.2 ships only SIDLite), so fall back to SIDLite then.
#if defined(__has_include)
#if __has_include(<sidplayfp/builders/residfp.h>)
#include <sidplayfp/builders/residfp.h>
#define NS_BUILDER ReSIDfpBuilder
#define NS_BUILDER_NAME "reSIDfp"
#elif __has_include(<sidplayfp/builders/sidlite.h>)
#include <sidplayfp/builders/sidlite.h>
#define NS_BUILDER SIDLiteBuilder
#define NS_BUILDER_NAME "SIDLite"
#endif
#endif
#ifndef NS_BUILDER
#include <sidplayfp/builders/residfp.h>
#define NS_BUILDER ReSIDfpBuilder
#define NS_BUILDER_NAME "reSIDfp"
#endif

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include <string>
#include <vector>

#define NS_VERSION (LIBSIDPLAYFP_VERSION_MAJ * 100 + LIBSIDPLAYFP_VERSION_MIN)
#if NS_VERSION < 206
#error "NIRUSID needs libsidplayfp 2.6 or newer"
#endif
#if NS_VERSION >= 215
#define NS_NEW_PLAY 1
#endif

struct ns_player {
    sidplayfp engine;
    NS_BUILDER builder;
    SidTune *tune;
    std::string error;
    std::vector<uint8_t> kernal, basic, chargen;
    bool created;
#ifdef NS_NEW_PLAY
    // Mixed frames produced but not yet handed out, as interleaved stereo.
    std::vector<short> fifo;
    size_t fifo_at;
    std::vector<short> mixbuf;
#endif
    ns_player() : builder("NIRUSID " NS_BUILDER_NAME), tune(nullptr), created(false) {
#ifdef NS_NEW_PLAY
        fifo_at = 0;
#endif
    }
    ~ns_player() {
        engine.load(nullptr);
        delete tune;
    }
    void clear_fifo() {
#ifdef NS_NEW_PLAY
        fifo.clear();
        fifo_at = 0;
#endif
    }
};

static const unsigned NS_CYCLES = 2000;

extern "C" {

ns_player *ns_new(void) {
    return new (std::nothrow) ns_player();
}

void ns_free(ns_player *p) {
    delete p;
}

const char *ns_error(const ns_player *p) {
    return p->error.c_str();
}

// The SID emulation this build uses: "reSIDfp" or "SIDLite".
const char *ns_engine(void) {
    return NS_BUILDER_NAME;
}

const char *ns_version(void) {
    static char v[32];
    snprintf(v, sizeof v, "%d.%d.%d", LIBSIDPLAYFP_VERSION_MAJ, LIBSIDPLAYFP_VERSION_MIN,
             LIBSIDPLAYFP_VERSION_LEV);
    return v;
}

// ROM images: 8 KiB kernal and basic, 4 KiB chargen; a null pointer keeps
// libsidplayfp's own replacement.
void ns_set_roms(ns_player *p, const uint8_t *kernal, const uint8_t *basic, const uint8_t *chargen) {
    p->kernal.clear();
    p->basic.clear();
    p->chargen.clear();
    if (kernal)
        p->kernal.assign(kernal, kernal + 8192);
    if (basic)
        p->basic.assign(basic, basic + 8192);
    if (chargen)
        p->chargen.assign(chargen, chargen + 4096);
    p->engine.setRoms(p->kernal.empty() ? nullptr : p->kernal.data(),
                      p->basic.empty() ? nullptr : p->basic.data(),
                      p->chargen.empty() ? nullptr : p->chargen.data());
}

// model: 0 auto, 1 6581, 2 8580. clock: 0 auto, 1 PAL, 2 NTSC.
// Returns the chosen subtune (1-based) or 0 on error (see ns_error).
unsigned ns_load(ns_player *p, const uint8_t *data, uint32_t len, unsigned song, int model, int clock,
                 uint32_t rate, int resample) {
    p->engine.load(nullptr);
    p->clear_fifo();
    delete p->tune;
    p->tune = new (std::nothrow) SidTune(data, len);
    if (!p->tune || !p->tune->getStatus()) {
        p->error = p->tune ? p->tune->statusString() : "out of memory";
        delete p->tune;
        p->tune = nullptr;
        return 0;
    }
    unsigned chosen = p->tune->selectSong(song);
#if NS_VERSION < 300
    if (!p->created) {
        p->builder.create(p->engine.info().maxsids());
        if (!p->builder.getStatus()) {
            p->error = p->builder.error();
            return 0;
        }
        p->created = true;
    }
#endif
    SidConfig cfg = p->engine.config();
    cfg.sidEmulation = &p->builder;
    cfg.frequency = rate;
#if NS_VERSION < 300
    cfg.playback = SidConfig::STEREO;
    cfg.fastSampling = false;
#endif
    cfg.samplingMethod = resample ? SidConfig::RESAMPLE_INTERPOLATE : SidConfig::INTERPOLATE;
    cfg.forceSidModel = model != 0;
    cfg.defaultSidModel = model == 2 ? SidConfig::MOS8580 : SidConfig::MOS6581;
    if (model == 0) {
        const SidTuneInfo *info = p->tune->getInfo();
        cfg.defaultSidModel = info->sidModel(0) == SidTuneInfo::SIDMODEL_8580 ? SidConfig::MOS8580
                                                                              : SidConfig::MOS6581;
    }
    cfg.forceC64Model = clock != 0;
    cfg.defaultC64Model = clock == 2 ? SidConfig::NTSC : SidConfig::PAL;
    if (!p->engine.config(cfg)) {
        p->error = p->engine.error();
        return 0;
    }
    if (!p->engine.load(p->tune)) {
        p->error = p->engine.error();
        return 0;
    }
#ifdef NS_NEW_PLAY
    p->engine.initMixer(true);
#endif
    p->error.clear();
    return chosen;
}

// Fill `frames` stereo frames (2 * frames samples). Returns the frames
// produced; fewer means the engine stopped (see ns_error).
uint32_t ns_play(ns_player *p, int16_t *buf, uint32_t frames) {
    if (!p->tune)
        return 0;
#ifdef NS_NEW_PLAY
    const size_t want = (size_t)frames * 2;
    size_t out = 0;
    while (out < want) {
        if (p->fifo_at >= p->fifo.size()) {
            p->fifo.clear();
            p->fifo_at = 0;
            int n = p->engine.play(NS_CYCLES);
            if (n < 0) {
                p->error = p->engine.error();
                break;
            }
            if (n == 0) {
                p->error = "the engine produced no samples";
                break;
            }
            p->mixbuf.resize((size_t)n * 2 + 16);
            unsigned m = p->engine.mix(p->mixbuf.data(), (unsigned)n);
            p->fifo.assign(p->mixbuf.begin(), p->mixbuf.begin() + m);
            continue;
        }
        size_t take = p->fifo.size() - p->fifo_at;
        if (take > want - out)
            take = want - out;
        memcpy(buf + out, p->fifo.data() + p->fifo_at, take * sizeof(short));
        p->fifo_at += take;
        out += take;
    }
    return (uint32_t)(out / 2);
#else
    uint32_t n = p->engine.play(buf, frames * 2);
    if (n < frames * 2 && !p->engine.isPlaying())
        p->error = p->engine.error();
    return n / 2;
#endif
}

// Run the emulation without output until the clock reaches `ms` (seeking
// forward). Returns 1 when it got there.
int ns_skip_to(ns_player *p, uint32_t ms) {
    if (!p->tune)
        return 0;
    p->clear_fifo();
#ifdef NS_NEW_PLAY
    while (p->engine.timeMs() < ms) {
        if (p->engine.play(20000) <= 0) {
            p->error = p->engine.error();
            return 0;
        }
    }
#else
    std::vector<short> scratch(4096);
    p->engine.fastForward(3200);
    while (p->engine.timeMs() < ms) {
        uint32_t n = p->engine.play(scratch.data(), (uint32_t)scratch.size());
        if (n < scratch.size() && !p->engine.isPlaying()) {
            p->error = p->engine.error();
            p->engine.fastForward(100);
            return 0;
        }
    }
    p->engine.fastForward(100);
#endif
    return 1;
}

int ns_regs(ns_player *p, unsigned chip, uint8_t *out32) {
    return p->engine.getSidStatus(chip, out32) ? 1 : 0;
}

// `enable` goes to sidplayfp::mute as it is. The header says true unmutes,
// but the library hands it to the emulation as the "muted" flag (2.6 and
// the 3.x source). The Rust side measures it once (mute_flag_is_audible).
void ns_mute(ns_player *p, unsigned chip, unsigned voice, int enable) {
    p->engine.mute(chip, voice, enable != 0);
}

uint32_t ns_time_ms(const ns_player *p) {
    return p->engine.timeMs();
}

// What the loaded tune says about itself.
int ns_chips(const ns_player *p) {
    return p->tune ? p->tune->getInfo()->sidChips() : 0;
}

unsigned ns_chip_base(const ns_player *p, unsigned i) {
    return p->tune ? p->tune->getInfo()->sidChipBase(i) : 0;
}

// The HVSC fingerprints libsidplayfp computes (old and new method), as 32
// hex digits plus NUL in `out`. Used by the tests to check NIRUSID's own.
int ns_md5(ns_player *p, int newer, char *out) {
    if (!p->tune)
        return 0;
    const char *m = newer ? p->tune->createMD5New(out) : p->tune->createMD5(out);
    return m ? 1 : 0;
}

} // extern "C"
