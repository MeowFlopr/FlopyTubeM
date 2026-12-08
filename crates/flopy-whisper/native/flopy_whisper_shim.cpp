#include "whisper.h"

#include <cstdlib>
#include <cstring>
#include <mutex>
#include <string>

#ifdef _WIN32
#define FLOPY_STRDUP _strdup
#else
#define FLOPY_STRDUP strdup
#endif

extern "C" {

struct FlopyWhisperSegment {
    int64_t t0_ms;
    int64_t t1_ms;
    float no_speech_prob;
    char* text;
};

struct FlopyWhisperResult {
    FlopyWhisperSegment* segments;
    size_t count;
    char* error;
};

static std::mutex g_whisper_mutex;
static std::string g_cached_model_path;
static whisper_context* g_cached_ctx = nullptr;

static FlopyWhisperResult* make_error(const char* msg) {
    auto* res = static_cast<FlopyWhisperResult*>(std::calloc(1, sizeof(FlopyWhisperResult)));
    if (res && msg) {
        res->error = FLOPY_STRDUP(msg);
    }
    return res;
}

void flopy_whisper_unload_model() {
    std::lock_guard<std::mutex> lock(g_whisper_mutex);
    if (g_cached_ctx) {
        whisper_free(g_cached_ctx);
        g_cached_ctx = nullptr;
    }
    g_cached_model_path.clear();
}

FlopyWhisperResult* flopy_whisper_transcribe(
    const char* model_path,
    const float* samples,
    size_t n_samples,
    const char* language,
    const char* initial_prompt,
    int n_threads
) {
    if (!model_path || !samples || n_samples == 0) {
        return make_error("Invalid input model or audio buffer");
    }

    std::lock_guard<std::mutex> lock(g_whisper_mutex);

    if (!g_cached_ctx || g_cached_model_path != model_path) {
        if (g_cached_ctx) {
            whisper_free(g_cached_ctx);
            g_cached_ctx = nullptr;
            g_cached_model_path.clear();
        }
        whisper_context_params cparams = whisper_context_default_params();
        cparams.use_gpu = false;
        cparams.flash_attn = true;

        g_cached_ctx = whisper_init_from_file_with_params(model_path, cparams);
        if (!g_cached_ctx) {
            return make_error("Failed to load GGML Whisper model");
        }
        g_cached_model_path = model_path;
    }

    whisper_full_params wparams = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    wparams.print_progress = false;
    wparams.print_realtime = false;
    wparams.print_special = false;
    wparams.print_timestamps = false;
    wparams.translate = false;
    wparams.single_segment = false;
    wparams.token_timestamps = false;
    wparams.no_context = true;
    wparams.n_max_text_ctx = 0;
    wparams.suppress_blank = true;
    wparams.suppress_nst = true;
    wparams.temperature = 0.0f;
    wparams.temperature_inc = 0.2f;
    wparams.entropy_thold = 2.2f;
    wparams.logprob_thold = -1.0f;
    wparams.no_speech_thold = 0.6f;
    wparams.greedy.best_of = 1;
    wparams.n_threads = n_threads > 0 ? n_threads : 4;
    wparams.language = (language && language[0] && std::strcmp(language, "auto") != 0)
        ? language
        : "auto";
    if (initial_prompt && initial_prompt[0]) {
        wparams.initial_prompt = initial_prompt;
    }

    int rc = whisper_full(g_cached_ctx, wparams, samples, static_cast<int>(n_samples));
    if (rc != 0) {
        return make_error("Whisper inference failed");
    }

    int n_seg = whisper_full_n_segments(g_cached_ctx);
    auto* res = static_cast<FlopyWhisperResult*>(std::calloc(1, sizeof(FlopyWhisperResult)));
    if (!res) {
        return nullptr;
    }

    if (n_seg > 0) {
        res->segments = static_cast<FlopyWhisperSegment*>(
            std::calloc(static_cast<size_t>(n_seg), sizeof(FlopyWhisperSegment))
        );
        res->count = static_cast<size_t>(n_seg);
        for (int i = 0; i < n_seg; ++i) {
            const char* txt = whisper_full_get_segment_text(g_cached_ctx, i);
            res->segments[i].t0_ms = whisper_full_get_segment_t0(g_cached_ctx, i) * 10;
            res->segments[i].t1_ms = whisper_full_get_segment_t1(g_cached_ctx, i) * 10;
            res->segments[i].no_speech_prob = whisper_full_get_segment_no_speech_prob(g_cached_ctx, i);
            res->segments[i].text = FLOPY_STRDUP(txt ? txt : "");
        }
    }

    return res;
}

void flopy_whisper_free_result(FlopyWhisperResult* res) {
    if (!res) return;
    if (res->segments) {
        for (size_t i = 0; i < res->count; ++i) {
            std::free(res->segments[i].text);
        }
        std::free(res->segments);
    }
    std::free(res->error);
    std::free(res);
}

}
