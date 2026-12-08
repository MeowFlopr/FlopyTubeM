#include "sherpa_c_api.h"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#define FLOPY_STRDUP _strdup
#else
#include <dlfcn.h>
#define FLOPY_STRDUP strdup
#endif

namespace {

#ifdef _WIN32
std::wstring utf8_to_wide(const std::string& s) {
    if (s.empty()) return {};
    int len = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), static_cast<int>(s.size()), nullptr, 0);
    if (len <= 0) return {};
    std::wstring out(static_cast<size_t>(len), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.c_str(), static_cast<int>(s.size()), out.data(), len);
    return out;
}

bool file_exists(const std::string& path) {
    std::wstring w = utf8_to_wide(path);
    if (w.empty()) return false;
    DWORD attr = GetFileAttributesW(w.c_str());
    return attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY) == 0;
}

HMODULE load_win_dll(const std::string& runtime_dir, const wchar_t* dll_name) {
    if (!runtime_dir.empty()) {
        std::wstring full = utf8_to_wide(runtime_dir);
        if (!full.empty() && full.back() != L'\\' && full.back() != L'/') {
            full.push_back(L'\\');
        }
        full += dll_name;
        HMODULE h = LoadLibraryExW(full.c_str(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
        if (h) return h;
    }
    wchar_t exe_path[MAX_PATH] = {};
    DWORD n = GetModuleFileNameW(nullptr, exe_path, MAX_PATH);
    if (n > 0 && n < MAX_PATH) {
        std::wstring exe_dir(exe_path, n);
        auto pos = exe_dir.find_last_of(L"\\/");
        if (pos != std::wstring::npos) {
            std::wstring cand = exe_dir.substr(0, pos + 1) + dll_name;
            HMODULE h = LoadLibraryExW(cand.c_str(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
            if (h) return h;
        }
    }
    return LoadLibraryW(dll_name);
}
#else
bool file_exists(const std::string& path) {
    FILE* f = std::fopen(path.c_str(), "rb");
    if (f) {
        std::fclose(f);
        return true;
    }
    return false;
}
#endif

std::string join_path(const std::string& dir, const char* name) {
    if (dir.empty()) return name;
    char back = dir.back();
    if (back == '/' || back == '\\') return dir + name;
#ifdef _WIN32
    return dir + "\\" + name;
#else
    return dir + "/" + name;
#endif
}

std::string pick_existing(const std::string& dir, const char* primary, const char* fallback) {
    std::string p = join_path(dir, primary);
    if (file_exists(p)) return p;
    if (fallback) {
        std::string f = join_path(dir, fallback);
        if (file_exists(f)) return f;
    }
    return p;
}

struct SherpaApi {
    bool loaded = false;
#ifdef _WIN32
    HMODULE mod_ort = nullptr;
    HMODULE mod_sherpa = nullptr;
#else
    void* mod_cxx = nullptr;
    void* mod_ort = nullptr;
    void* mod_sherpa = nullptr;
#endif

    decltype(&SherpaOnnxCreateOfflineRecognizer) CreateOfflineRecognizer = nullptr;
    decltype(&SherpaOnnxDestroyOfflineRecognizer) DestroyOfflineRecognizer = nullptr;
    decltype(&SherpaOnnxCreateOfflineStream) CreateOfflineStream = nullptr;
    decltype(&SherpaOnnxDestroyOfflineStream) DestroyOfflineStream = nullptr;
    decltype(&SherpaOnnxAcceptWaveformOffline) AcceptWaveformOffline = nullptr;
    decltype(&SherpaOnnxDecodeOfflineStream) DecodeOfflineStream = nullptr;
    decltype(&SherpaOnnxGetOfflineStreamResult) GetOfflineStreamResult = nullptr;
    decltype(&SherpaOnnxDestroyOfflineRecognizerResult) DestroyOfflineRecognizerResult = nullptr;

    decltype(&SherpaOnnxCreateVoiceActivityDetector) CreateVoiceActivityDetector = nullptr;
    decltype(&SherpaOnnxDestroyVoiceActivityDetector) DestroyVoiceActivityDetector = nullptr;
    decltype(&SherpaOnnxVoiceActivityDetectorAcceptWaveform) VoiceActivityDetectorAcceptWaveform = nullptr;
    decltype(&SherpaOnnxVoiceActivityDetectorEmpty) VoiceActivityDetectorEmpty = nullptr;
    decltype(&SherpaOnnxVoiceActivityDetectorFront) VoiceActivityDetectorFront = nullptr;
    decltype(&SherpaOnnxVoiceActivityDetectorPop) VoiceActivityDetectorPop = nullptr;
    decltype(&SherpaOnnxVoiceActivityDetectorFlush) VoiceActivityDetectorFlush = nullptr;
    decltype(&SherpaOnnxDestroySpeechSegment) DestroySpeechSegment = nullptr;

    decltype(&SherpaOnnxCreateOfflineSourceSeparation) CreateOfflineSourceSeparation = nullptr;
    decltype(&SherpaOnnxDestroyOfflineSourceSeparation) DestroyOfflineSourceSeparation = nullptr;
    decltype(&SherpaOnnxOfflineSourceSeparationProcess) OfflineSourceSeparationProcess = nullptr;
    decltype(&SherpaOnnxDestroySourceSeparationOutput) DestroySourceSeparationOutput = nullptr;

    template <typename T>
    bool sym(const char* name, T& out) {
#ifdef _WIN32
        out = reinterpret_cast<T>(GetProcAddress(mod_sherpa, name));
#else
        out = reinterpret_cast<T>(dlsym(mod_sherpa, name));
#endif
        return out != nullptr;
    }

    bool ensure_loaded(const char* runtime_dir_cstr) {
        if (loaded) return true;
        std::string rdir = runtime_dir_cstr ? runtime_dir_cstr : "";
#ifdef _WIN32
        if (!mod_ort) {
            mod_ort = load_win_dll(rdir, L"onnxruntime.dll");
        }
        if (!mod_sherpa) {
            mod_sherpa = load_win_dll(rdir, L"sherpa-onnx-c-api.dll");
        }
        if (!mod_sherpa) return false;
#else
        if (!mod_cxx) {
            mod_cxx = dlopen("libc++_shared.so", RTLD_NOW | RTLD_GLOBAL);
        }
        if (!mod_ort) {
            if (!rdir.empty()) {
                std::string p = join_path(rdir, "libonnxruntime.so");
                if (file_exists(p)) mod_ort = dlopen(p.c_str(), RTLD_NOW | RTLD_GLOBAL);
            }
            if (!mod_ort) mod_ort = dlopen("libonnxruntime.so", RTLD_NOW | RTLD_GLOBAL);
        }
        if (!mod_sherpa) {
            if (!rdir.empty()) {
                std::string p = join_path(rdir, "libsherpa-onnx-c-api.so");
                if (file_exists(p)) mod_sherpa = dlopen(p.c_str(), RTLD_NOW);
            }
            if (!mod_sherpa) mod_sherpa = dlopen("libsherpa-onnx-c-api.so", RTLD_NOW);
        }
        if (!mod_sherpa) return false;
#endif

        bool ok = true;
        ok &= sym("SherpaOnnxCreateOfflineRecognizer", CreateOfflineRecognizer);
        ok &= sym("SherpaOnnxDestroyOfflineRecognizer", DestroyOfflineRecognizer);
        ok &= sym("SherpaOnnxCreateOfflineStream", CreateOfflineStream);
        ok &= sym("SherpaOnnxDestroyOfflineStream", DestroyOfflineStream);
        ok &= sym("SherpaOnnxAcceptWaveformOffline", AcceptWaveformOffline);
        ok &= sym("SherpaOnnxDecodeOfflineStream", DecodeOfflineStream);
        ok &= sym("SherpaOnnxGetOfflineStreamResult", GetOfflineStreamResult);
        ok &= sym("SherpaOnnxDestroyOfflineRecognizerResult", DestroyOfflineRecognizerResult);

        ok &= sym("SherpaOnnxCreateVoiceActivityDetector", CreateVoiceActivityDetector);
        ok &= sym("SherpaOnnxDestroyVoiceActivityDetector", DestroyVoiceActivityDetector);
        ok &= sym("SherpaOnnxVoiceActivityDetectorAcceptWaveform", VoiceActivityDetectorAcceptWaveform);
        ok &= sym("SherpaOnnxVoiceActivityDetectorEmpty", VoiceActivityDetectorEmpty);
        ok &= sym("SherpaOnnxVoiceActivityDetectorFront", VoiceActivityDetectorFront);
        ok &= sym("SherpaOnnxVoiceActivityDetectorPop", VoiceActivityDetectorPop);
        ok &= sym("SherpaOnnxVoiceActivityDetectorFlush", VoiceActivityDetectorFlush);
        ok &= sym("SherpaOnnxDestroySpeechSegment", DestroySpeechSegment);

        // Source separation is optional for forward compatibility, load if present.
        sym("SherpaOnnxCreateOfflineSourceSeparation", CreateOfflineSourceSeparation);
        sym("SherpaOnnxDestroyOfflineSourceSeparation", DestroyOfflineSourceSeparation);
        sym("SherpaOnnxOfflineSourceSeparationProcess", OfflineSourceSeparationProcess);
        sym("SherpaOnnxDestroySourceSeparationOutput", DestroySourceSeparationOutput);

        loaded = ok;
        return ok;
    }
};

static std::mutex g_sherpa_mutex;
static SherpaApi g_api;

static const SherpaOnnxOfflineRecognizer* g_cached_asr = nullptr;
static int g_cached_asr_kind = 0;
static std::string g_cached_asr_dir;
static std::string g_cached_asr_lang;
static int g_cached_asr_threads = 0;

static const SherpaOnnxOfflineSourceSeparation* g_cached_uvr = nullptr;
static std::string g_cached_uvr_path;
static int g_cached_uvr_threads = 0;

}  // namespace

extern "C" {

struct FlopySherpaVadSegment {
    int64_t start_sample;
    int32_t n_samples;
};

struct FlopySherpaVadResult {
    FlopySherpaVadSegment* segments;
    size_t count;
    char* error;
};

struct FlopySherpaUvrResult {
    float* mono_samples;
    size_t count;
    int32_t sample_rate;
    char* error;
};

struct FlopySherpaAsrResult {
    char* text;
    int64_t* token_ms;
    char** tokens;
    size_t token_count;
    char* error;
};

static FlopySherpaVadResult* make_vad_err(const char* msg) {
    auto* r = static_cast<FlopySherpaVadResult*>(std::calloc(1, sizeof(FlopySherpaVadResult)));
    if (r && msg) r->error = FLOPY_STRDUP(msg);
    return r;
}

static FlopySherpaUvrResult* make_uvr_err(const char* msg) {
    auto* r = static_cast<FlopySherpaUvrResult*>(std::calloc(1, sizeof(FlopySherpaUvrResult)));
    if (r && msg) r->error = FLOPY_STRDUP(msg);
    return r;
}

static FlopySherpaAsrResult* make_asr_err(const char* msg) {
    auto* r = static_cast<FlopySherpaAsrResult*>(std::calloc(1, sizeof(FlopySherpaAsrResult)));
    if (r && msg) r->error = FLOPY_STRDUP(msg);
    return r;
}

int flopy_sherpa_is_available(const char* runtime_dir) {
    std::lock_guard<std::mutex> lock(g_sherpa_mutex);
    return g_api.ensure_loaded(runtime_dir) ? 1 : 0;
}

void flopy_sherpa_unload_all() {
    std::lock_guard<std::mutex> lock(g_sherpa_mutex);
    if (g_cached_asr && g_api.DestroyOfflineRecognizer) {
        g_api.DestroyOfflineRecognizer(g_cached_asr);
    }
    g_cached_asr = nullptr;
    g_cached_asr_kind = 0;
    g_cached_asr_dir.clear();
    g_cached_asr_lang.clear();
    g_cached_asr_threads = 0;

    if (g_cached_uvr && g_api.DestroyOfflineSourceSeparation) {
        g_api.DestroyOfflineSourceSeparation(g_cached_uvr);
    }
    g_cached_uvr = nullptr;
    g_cached_uvr_path.clear();
    g_cached_uvr_threads = 0;
}

FlopySherpaVadResult* flopy_sherpa_vad_split(
    const char* runtime_dir,
    const char* vad_model_path,
    const float* samples,
    size_t n_samples,
    int n_threads
) {
    if (!vad_model_path || !samples || n_samples == 0) {
        return make_vad_err("Invalid VAD input");
    }

    std::lock_guard<std::mutex> lock(g_sherpa_mutex);
    if (!g_api.ensure_loaded(runtime_dir)) {
        return make_vad_err("Sherpa-ONNX runtime library is not available");
    }

    SherpaOnnxVadModelConfig cfg;
    std::memset(&cfg, 0, sizeof(cfg));
    cfg.silero_vad.model = vad_model_path;
    cfg.silero_vad.threshold = 0.30f;
    cfg.silero_vad.min_silence_duration = 0.45f;
    cfg.silero_vad.min_speech_duration = 0.25f;
    cfg.silero_vad.max_speech_duration = 12.0f;
    cfg.silero_vad.window_size = 512;
    cfg.sample_rate = 16000;
    cfg.num_threads = std::max(1, std::min(n_threads, 2));
    cfg.provider = "cpu";
    cfg.debug = 0;

    const SherpaOnnxVoiceActivityDetector* vad =
        g_api.CreateVoiceActivityDetector(&cfg, 30.0f);
    if (!vad) {
        return make_vad_err("Failed to create Silero VAD detector");
    }

    std::vector<FlopySherpaVadSegment> segs;
    auto drain = [&]() {
        while (!g_api.VoiceActivityDetectorEmpty(vad)) {
            const SherpaOnnxSpeechSegment* seg = g_api.VoiceActivityDetectorFront(vad);
            if (seg && seg->start >= 0 && seg->n > 0) {
                segs.push_back(FlopySherpaVadSegment{seg->start, seg->n});
            }
            if (seg) g_api.DestroySpeechSegment(seg);
            g_api.VoiceActivityDetectorPop(vad);
        }
    };

    const size_t win = 512;
    for (size_t i = 0; i + win <= n_samples; i += win) {
        g_api.VoiceActivityDetectorAcceptWaveform(vad, samples + i, static_cast<int32_t>(win));
        drain();
    }
    size_t rem = n_samples % win;
    if (rem > 0) {
        std::vector<float> tail(win, 0.0f);
        std::memcpy(tail.data(), samples + (n_samples - rem), rem * sizeof(float));
        g_api.VoiceActivityDetectorAcceptWaveform(vad, tail.data(), static_cast<int32_t>(win));
        drain();
    }
    g_api.VoiceActivityDetectorFlush(vad);
    drain();
    g_api.DestroyVoiceActivityDetector(vad);

    auto* res = static_cast<FlopySherpaVadResult*>(std::calloc(1, sizeof(FlopySherpaVadResult)));
    if (!res) return nullptr;
    if (!segs.empty()) {
        res->segments = static_cast<FlopySherpaVadSegment*>(
            std::calloc(segs.size(), sizeof(FlopySherpaVadSegment)));
        if (res->segments) {
            std::memcpy(res->segments, segs.data(), segs.size() * sizeof(FlopySherpaVadSegment));
            res->count = segs.size();
        }
    }
    return res;
}

void flopy_sherpa_free_vad_result(FlopySherpaVadResult* res) {
    if (!res) return;
    std::free(res->segments);
    std::free(res->error);
    std::free(res);
}

FlopySherpaUvrResult* flopy_sherpa_separate_vocals(
    const char* runtime_dir,
    const char* uvr_model_path,
    const float* left,
    const float* right,
    size_t n_samples,
    int sample_rate,
    int n_threads
) {
    if (!uvr_model_path || !left || !right || n_samples == 0 || sample_rate <= 0) {
        return make_uvr_err("Invalid UVR input");
    }

    std::lock_guard<std::mutex> lock(g_sherpa_mutex);
    if (!g_api.ensure_loaded(runtime_dir) ||
        !g_api.CreateOfflineSourceSeparation ||
        !g_api.OfflineSourceSeparationProcess) {
        return make_uvr_err("Sherpa-ONNX source separation is unavailable in runtime");
    }

    int threads = n_threads > 0 ? n_threads : 4;
    if (!g_cached_uvr || g_cached_uvr_path != uvr_model_path || g_cached_uvr_threads != threads) {
        if (g_cached_uvr) {
            g_api.DestroyOfflineSourceSeparation(g_cached_uvr);
            g_cached_uvr = nullptr;
        }
        SherpaOnnxOfflineSourceSeparationConfig cfg;
        std::memset(&cfg, 0, sizeof(cfg));
        cfg.model.uvr.model = uvr_model_path;
        cfg.model.num_threads = threads;
        cfg.model.provider = "cpu";
        cfg.model.debug = 0;

        g_cached_uvr = g_api.CreateOfflineSourceSeparation(&cfg);
        if (!g_cached_uvr) {
            return make_uvr_err("Failed to load UVR MDX-Net model");
        }
        g_cached_uvr_path = uvr_model_path;
        g_cached_uvr_threads = threads;
    }

    const float* channels[2] = {left, right};
    const SherpaOnnxSourceSeparationOutput* out = g_api.OfflineSourceSeparationProcess(
        g_cached_uvr, channels, 2, static_cast<int32_t>(n_samples), sample_rate);
    if (!out || out->num_stems < 1 || !out->stems || out->stems[0].n <= 0 ||
        out->stems[0].num_channels < 1 || !out->stems[0].samples) {
        if (out) g_api.DestroySourceSeparationOutput(out);
        return make_uvr_err("UVR vocal separation failed");
    }

    const SherpaOnnxSourceSeparationStem& vocals = out->stems[0];
    size_t count = static_cast<size_t>(vocals.n);
    int32_t nc = vocals.num_channels;

    auto* res = static_cast<FlopySherpaUvrResult*>(std::calloc(1, sizeof(FlopySherpaUvrResult)));
    if (!res) {
        g_api.DestroySourceSeparationOutput(out);
        return nullptr;
    }
    res->mono_samples = static_cast<float*>(std::malloc(count * sizeof(float)));
    if (!res->mono_samples) {
        g_api.DestroySourceSeparationOutput(out);
        std::free(res);
        return make_uvr_err("Out of memory allocating UVR output");
    }
    res->count = count;
    res->sample_rate = out->sample_rate;

    for (size_t i = 0; i < count; ++i) {
        float acc = 0.0f;
        for (int32_t c = 0; c < nc; ++c) {
            acc += vocals.samples[c][i];
        }
        res->mono_samples[i] = acc / static_cast<float>(nc);
    }

    g_api.DestroySourceSeparationOutput(out);
    return res;
}

void flopy_sherpa_free_uvr_result(FlopySherpaUvrResult* res) {
    if (!res) return;
    std::free(res->mono_samples);
    std::free(res->error);
    std::free(res);
}

FlopySherpaAsrResult* flopy_sherpa_transcribe_segment(
    const char* runtime_dir,
    int model_kind,
    const char* model_dir,
    const char* language,
    const float* samples,
    size_t n_samples,
    int n_threads
) {
    if (!model_dir || !samples || n_samples == 0) {
        return make_asr_err("Invalid Sherpa ASR input");
    }

    std::lock_guard<std::mutex> lock(g_sherpa_mutex);
    if (!g_api.ensure_loaded(runtime_dir)) {
        return make_asr_err("Sherpa-ONNX runtime library is not available");
    }

    std::string dir(model_dir);
    std::string lang = (language && language[0]) ? language : "auto";
    if (model_kind == 1) {
        // SenseVoice supports auto, zh, en, yue, ja, ko.
        if (lang != "auto" && lang != "zh" && lang != "en" && lang != "yue" && lang != "ja" && lang != "ko") {
            lang = "auto";
        }
    }
    int threads = n_threads > 0 ? n_threads : 4;

    if (!g_cached_asr ||
        g_cached_asr_kind != model_kind ||
        g_cached_asr_dir != dir ||
        g_cached_asr_lang != lang ||
        g_cached_asr_threads != threads) {
        if (g_cached_asr) {
            g_api.DestroyOfflineRecognizer(g_cached_asr);
            g_cached_asr = nullptr;
        }

        SherpaOnnxOfflineRecognizerConfig cfg;
        std::memset(&cfg, 0, sizeof(cfg));
        cfg.feat_config.sample_rate = 16000;
        cfg.feat_config.feature_dim = (model_kind == 2) ? 64 : 80;
        cfg.model_config.num_threads = threads;
        cfg.model_config.provider = "cpu";
        cfg.model_config.debug = 0;
        cfg.decoding_method = "greedy_search";

        std::string p_model;
        std::string p_enc;
        std::string p_dec;
        std::string p_joiner;
        std::string p_conv;
        std::string p_tok;
        std::string p_tokens = join_path(dir, "tokens.txt");

        if (model_kind == 1) {
            // SenseVoice
            p_model = pick_existing(dir, "model.int8.onnx", "model.onnx");
            cfg.model_config.sense_voice.model = p_model.c_str();
            cfg.model_config.sense_voice.language = lang.c_str();
            cfg.model_config.sense_voice.use_itn = 1;
            cfg.model_config.tokens = p_tokens.c_str();
        } else if (model_kind == 2 || model_kind == 3) {
            // GigaAM v4 (kind 2, 64 bins) or Parakeet TDT v3 (kind 3, 80 bins)
            p_enc = pick_existing(dir, "encoder.int8.onnx", "encoder.onnx");
            p_dec = (model_kind == 2)
                ? pick_existing(dir, "decoder.onnx", "decoder.int8.onnx")
                : pick_existing(dir, "decoder.int8.onnx", "decoder.onnx");
            p_joiner = (model_kind == 2)
                ? pick_existing(dir, "joiner.onnx", "joiner.int8.onnx")
                : pick_existing(dir, "joiner.int8.onnx", "joiner.onnx");
            cfg.model_config.transducer.encoder = p_enc.c_str();
            cfg.model_config.transducer.decoder = p_dec.c_str();
            cfg.model_config.transducer.joiner = p_joiner.c_str();
            cfg.model_config.tokens = p_tokens.c_str();
            cfg.model_config.model_type = "nemo_transducer";
        } else if (model_kind == 4) {
            // Qwen3-ASR 0.6B
            p_conv = pick_existing(dir, "conv_frontend.onnx", "conv_frontend.int8.onnx");
            p_enc = pick_existing(dir, "encoder.int8.onnx", "encoder.onnx");
            p_dec = pick_existing(dir, "decoder.int8.onnx", "decoder.onnx");
            p_tok = join_path(dir, "tokenizer");
            cfg.model_config.qwen3_asr.conv_frontend = p_conv.c_str();
            cfg.model_config.qwen3_asr.encoder = p_enc.c_str();
            cfg.model_config.qwen3_asr.decoder = p_dec.c_str();
            cfg.model_config.qwen3_asr.tokenizer = p_tok.c_str();
            cfg.model_config.qwen3_asr.max_total_len = 512;
            cfg.model_config.qwen3_asr.max_new_tokens = 128;
            cfg.model_config.qwen3_asr.temperature = 1e-6f;
            cfg.model_config.qwen3_asr.top_p = 0.8f;
            cfg.model_config.qwen3_asr.seed = 42;
            cfg.model_config.qwen3_asr.hotwords = "";
        } else {
            return make_asr_err("Unsupported Sherpa model kind");
        }

        g_cached_asr = g_api.CreateOfflineRecognizer(&cfg);
        if (!g_cached_asr) {
            return make_asr_err("Failed to initialize Sherpa-ONNX offline recognizer");
        }
        g_cached_asr_kind = model_kind;
        g_cached_asr_dir = dir;
        g_cached_asr_lang = lang;
        g_cached_asr_threads = threads;
    }

    const SherpaOnnxOfflineStream* stream = g_api.CreateOfflineStream(g_cached_asr);
    if (!stream) {
        return make_asr_err("Failed to create Sherpa offline stream");
    }

    g_api.AcceptWaveformOffline(stream, 16000, samples, static_cast<int32_t>(n_samples));
    g_api.DecodeOfflineStream(g_cached_asr, stream);
    const SherpaOnnxOfflineRecognizerResult* r = g_api.GetOfflineStreamResult(stream);

    auto* res = static_cast<FlopySherpaAsrResult*>(std::calloc(1, sizeof(FlopySherpaAsrResult)));
    if (res && r) {
        res->text = FLOPY_STRDUP(r->text ? r->text : "");
        if (r->count > 0 && r->timestamps && r->tokens_arr) {
            size_t tc = static_cast<size_t>(r->count);
            res->token_ms = static_cast<int64_t*>(std::calloc(tc, sizeof(int64_t)));
            res->tokens = static_cast<char**>(std::calloc(tc, sizeof(char*)));
            if (res->token_ms && res->tokens) {
                res->token_count = tc;
                for (size_t i = 0; i < tc; ++i) {
                    res->token_ms[i] = static_cast<int64_t>(r->timestamps[i] * 1000.0f);
                    res->tokens[i] = FLOPY_STRDUP(r->tokens_arr[i] ? r->tokens_arr[i] : "");
                }
            }
        }
    }

    if (r) g_api.DestroyOfflineRecognizerResult(r);
    g_api.DestroyOfflineStream(stream);
    return res;
}

void flopy_sherpa_free_asr_result(FlopySherpaAsrResult* res) {
    if (!res) return;
    std::free(res->text);
    std::free(res->token_ms);
    if (res->tokens) {
        for (size_t i = 0; i < res->token_count; ++i) {
            std::free(res->tokens[i]);
        }
        std::free(res->tokens);
    }
    std::free(res->error);
    std::free(res);
}

}
