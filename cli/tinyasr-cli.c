/* tinyasr-cli: file-based tinyasr harness.
 *
 * Usage:
 *   tinyasr-cli --lang en|fr|tr --model PATH --vad PATH [--para PATH]
 *               [--threads N] [--beam N] [--newline] [--quiet] < audio.f32le
 *   tinyasr-cli --probe --model PATH --vad PATH [--lang CODE]
 *
 * Input: raw 16 kHz mono float32 little-endian samples on stdin.
 * Output: transcript on stdout (exact joined tinyasr text; no added trailing
 * newline unless --newline is passed). Diagnostics go to stderr.
 * Exit status is non-zero on any setup, input or transcription error.
 */
#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "tinyasr.h"
#include "tinyasr_join.h"

#define ERR_LEN 512
#define CHUNK_SAMPLES 8192

typedef struct {
    const char *lang;
    const char *model;
    const char *vad;
    const char *para;
    uint32_t threads;
    uint32_t beam;
    int threads_set;
    int probe;
    int newline;
    int quiet;
    int dump_pieces;
} Options;

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static void usage(FILE *out) {
    fprintf(out,
            "Usage:\n"
            "  tinyasr-cli --lang CODE --model PATH --vad PATH [--para PATH]\n"
            "              [--threads N] [--beam N] [--newline] [--quiet] [--dump-pieces] < audio.f32le\n"
            "  tinyasr-cli --probe --model PATH --vad PATH [--lang CODE]\n"
            "\n"
            "Input is raw 16 kHz mono float32 little-endian on stdin.\n"
            "Transcript is written to stdout; diagnostics go to stderr.\n");
}

static int parse_u32(const char *s, uint32_t *out) {
    if (!s || !*s) return 0;
    char *end = NULL;
    errno = 0;
    unsigned long v = strtoul(s, &end, 10);
    if (errno || !end || *end != '\0' || v > UINT32_MAX) return 0;
    *out = (uint32_t)v;
    return 1;
}

typedef struct {
    tinyasr_file *file;
    char *words;       /* accumulated JSON array of all word objects */
    size_t words_len;
    size_t words_cap;
    size_t pieces;
    size_t chunks;
    size_t samples;
    int error;
    char err[ERR_LEN];
} Sink;

static int sink_append(Sink *s, const char *data, size_t n) {
    if (s->words_len + n + 1 > s->words_cap) {
        size_t cap = s->words_cap ? s->words_cap : 4096;
        while (cap < s->words_len + n + 1) cap *= 2;
        char *p = realloc(s->words, cap);
        if (!p) {
            snprintf(s->err, sizeof s->err, "out of memory");
            s->error = 1;
            return 0;
        }
        s->words = p;
        s->words_cap = cap;
    }
    memcpy(s->words + s->words_len, data, n);
    s->words_len += n;
    s->words[s->words_len] = '\0';
    return 1;
}

/* Drain ready pieces. Each piece is a complete JSON array of word objects. */
static void drain(Sink *s, int quiet, int dump_pieces) {
    for (;;) {
        const char *piece = tinyasr_file_next(s->file);
        if (!piece) break;
        s->pieces++;
        if (dump_pieces) fprintf(stderr, "piece %zu: %s\n", s->pieces, piece);
        size_t n = strlen(piece);
        /* Trim whitespace around the array, then append its inner elements. */
        size_t a = 0, b = n;
        while (a < b && (piece[a] == ' ' || piece[a] == '\t' || piece[a] == '\n' || piece[a] == '\r')) a++;
        while (b > a && (piece[b - 1] == ' ' || piece[b - 1] == '\t' || piece[b - 1] == '\n' || piece[b - 1] == '\r')) b--;
        if (b <= a || piece[a] != '[' || piece[b - 1] != ']') {
            snprintf(s->err, sizeof s->err, "tinyasr returned malformed piece JSON");
            s->error = 1;
            return;
        }
        size_t inner_len = (b - a) - 2;
        if (inner_len == 0) continue;
        int has_words = s->words_len > 1; /* more than just "[" */
        if (!quiet && has_words) {
            /* separator only */
        }
        if (!sink_append(s, has_words ? "," : "", has_words ? 1 : 0)) return;
        if (!sink_append(s, piece + a + 1, inner_len)) return;
    }
}

static int push_samples(Sink *s, const float *pcm, size_t n, const Options *opt) {
    if (n == 0) return 1;
    tinyasr_file_push(s->file, pcm, n);
    s->chunks++;
    s->samples += n;
    drain(s, opt->quiet, opt->dump_pieces);
    return !s->error;
}

static int run_probe(const Options *opt) {
    char err[ERR_LEN] = {0};
    tinyasr_models *m = tinyasr_load_file(opt->model, opt->vad, err, sizeof err);
    if (!m) {
        fprintf(stderr, "tinyasr load failed: %s\n", err[0] ? err : "unknown error");
        return 1;
    }
    uint32_t version = tinyasr_version();
    uint32_t count = tinyasr_lang_count(m);
    fprintf(stderr, "tinyasr version %u; %u language(s) in %s:\n", version, count, opt->model);
    int found = 0;
    for (uint32_t i = 0; i < count; i++) {
        const char *code = tinyasr_lang(m, i);
        if (!code) continue;
        fprintf(stdout, "%s\n", code);
        if (opt->lang && strcasecmp(code, opt->lang) == 0) found = 1;
    }
    tinyasr_free(m);
    if (opt->lang) {
        if (!found) {
            fprintf(stderr, "language '%s' NOT found in model\n", opt->lang);
            return 1;
        }
        fprintf(stderr, "language '%s' present\n", opt->lang);
    }
    return 0;
}

int main(int argc, char **argv) {
    Options opt;
    memset(&opt, 0, sizeof opt);
    opt.threads = 4;

    for (int i = 1; i < argc; i++) {
        const char *a = argv[i];
        if (strcmp(a, "--help") == 0 || strcmp(a, "-h") == 0) {
            usage(stdout);
            return 0;
        } else if (strcmp(a, "--lang") == 0 && i + 1 < argc) {
            opt.lang = argv[++i];
        } else if (strcmp(a, "--model") == 0 && i + 1 < argc) {
            opt.model = argv[++i];
        } else if (strcmp(a, "--vad") == 0 && i + 1 < argc) {
            opt.vad = argv[++i];
        } else if (strcmp(a, "--para") == 0 && i + 1 < argc) {
            opt.para = argv[++i];
        } else if (strcmp(a, "--threads") == 0 && i + 1 < argc) {
            if (!parse_u32(argv[++i], &opt.threads) || opt.threads < 1) {
                fprintf(stderr, "invalid --threads value\n");
                return 2;
            }
            opt.threads_set = 1;
        } else if (strcmp(a, "--beam") == 0 && i + 1 < argc) {
            if (!parse_u32(argv[++i], &opt.beam)) {
                fprintf(stderr, "invalid --beam value\n");
                return 2;
            }
        } else if (strcmp(a, "--probe") == 0) {
            opt.probe = 1;
        } else if (strcmp(a, "--newline") == 0) {
            opt.newline = 1;
        } else if (strcmp(a, "--quiet") == 0) {
            opt.quiet = 1;
        } else if (strcmp(a, "--dump-pieces") == 0) {
            opt.dump_pieces = 1;
        } else if (strcmp(a, "--version") == 0) {
            printf("tinyasr-cli (tinyasr version %u)\n", tinyasr_version());
            return 0;
        } else {
            fprintf(stderr, "unknown or incomplete argument: %s\n", a);
            usage(stderr);
            return 2;
        }
    }

    if (!opt.model || !opt.vad) {
        fprintf(stderr, "--model and --vad are required\n");
        usage(stderr);
        return 2;
    }
    if (opt.probe) return run_probe(&opt);
    if (!opt.lang || !*opt.lang) {
        fprintf(stderr, "--lang is required\n");
        usage(stderr);
        return 2;
    }
    if (strchr(opt.lang, ',')) {
        fprintf(stderr, "tinyasr accepts exactly one language code, not a list\n");
        return 2;
    }

    char err[ERR_LEN] = {0};
    double t0 = now_ms();
    tinyasr_models *m = tinyasr_load_file(opt.model, opt.vad, err, sizeof err);
    double t_load = now_ms() - t0;
    if (!m) {
        fprintf(stderr, "tinyasr load failed: %s\n", err[0] ? err : "unknown error");
        return 1;
    }
    if (opt.threads_set || opt.threads != 4) {
        tinyasr_set_threads(m, opt.threads);
    } else {
        tinyasr_set_threads(m, opt.threads);
    }
    if (!opt.quiet) {
        fprintf(stderr, "loaded model in %.1f ms (tinyasr v%u, threads %u, languages:", t_load,
                tinyasr_version(), opt.threads);
        uint32_t lc = tinyasr_lang_count(m);
        for (uint32_t i = 0; i < lc; i++) fprintf(stderr, " %s", tinyasr_lang(m, i));
        fprintf(stderr, ")\n");
    }
    if (opt.para) {
        err[0] = '\0';
        if (tinyasr_set_para_file(m, opt.para, err, sizeof err) != 1) {
            fprintf(stderr, "tinyasr_set_para_file failed: %s\n", err[0] ? err : "unknown error");
            tinyasr_free(m);
            return 1;
        }
        if (!opt.quiet) fprintf(stderr, "paragraph model loaded: %s\n", opt.para);
    }

    err[0] = '\0';
    double t_start = now_ms();
    tinyasr_file *f = tinyasr_file_new(m, opt.lang, opt.beam, err, sizeof err);
    if (!f) {
        fprintf(stderr, "tinyasr_file_new failed: %s\n", err[0] ? err : "unknown error");
        tinyasr_free(m);
        return 1;
    }

    Sink sink;
    memset(&sink, 0, sizeof sink);
    sink.file = f;
    if (!sink_append(&sink, "[", 1)) {
        fprintf(stderr, "out of memory\n");
        tinyasr_file_free(f);
        tinyasr_free(m);
        return 1;
    }

    float chunk[CHUNK_SAMPLES];
    size_t chunk_n = 0;
    unsigned char inbuf[65536];
    unsigned char tail[4];
    size_t tail_n = 0;
    int input_error = 0;
    for (;;) {
        size_t n = fread(inbuf, 1, sizeof inbuf, stdin);
        if (n == 0) break;
        size_t i = 0;
        if (tail_n > 0) {
            while (tail_n < 4 && i < n) tail[tail_n++] = inbuf[i++];
            if (tail_n == 4) {
                float sample;
                memcpy(&sample, tail, sizeof sample);
                chunk[chunk_n++] = sample;
                tail_n = 0;
                if (chunk_n == CHUNK_SAMPLES) {
                    if (!push_samples(&sink, chunk, chunk_n, &opt)) { input_error = 1; break; }
                    chunk_n = 0;
                }
            }
        }
        while (i + 4 <= n) {
            float sample;
            memcpy(&sample, inbuf + i, sizeof sample);
            chunk[chunk_n++] = sample;
            i += 4;
            if (chunk_n == CHUNK_SAMPLES) {
                if (!push_samples(&sink, chunk, chunk_n, &opt)) { input_error = 1; break; }
                chunk_n = 0;
            }
        }
        if (input_error) break;
        while (i < n) tail[tail_n++] = inbuf[i++];
    }
    if (ferror(stdin)) {
        fprintf(stderr, "error reading stdin\n");
        input_error = 1;
    }
    if (!input_error && tail_n != 0) {
        fprintf(stderr, "input byte length is not a multiple of 4 (f32 samples)\n");
        input_error = 1;
    }
    if (!input_error && chunk_n > 0) {
        if (!push_samples(&sink, chunk, chunk_n, &opt)) input_error = 1;
    }
    if (!input_error) {
        tinyasr_file_finish(f);
        drain(&sink, opt.quiet, opt.dump_pieces);
        if (sink.error) input_error = 1;
    }
    if (input_error) {
        fprintf(stderr, "transcription failed: %s\n", sink.err[0] ? sink.err : "unknown error");
        free(sink.words);
        tinyasr_file_free(f);
        tinyasr_free(m);
        return 1;
    }
    if (!sink_append(&sink, "]", 1)) {
        fprintf(stderr, "out of memory\n");
        free(sink.words);
        tinyasr_file_free(f);
        tinyasr_free(m);
        return 1;
    }
    double t_transcribe = now_ms() - t_start;
    tinyasr_file_free(f);

    size_t out_len = 0;
    err[0] = '\0';
    char *text = tinytiro_join_words_json(sink.words, sink.words_len, &out_len, err, sizeof err);
    if (!text) {
        fprintf(stderr, "word join failed: %s\n", err[0] ? err : "unknown error");
        free(sink.words);
        tinyasr_free(m);
        return 1;
    }
    if (!opt.quiet) {
        double audio_s = (double)sink.samples / 16000.0;
        double wall_s = t_transcribe / 1000.0;
        fprintf(stderr,
                "samples %zu (%.2f s audio), chunks %zu, pieces %zu, transcribe %.0f ms (%.1fx realtime), transcript %zu bytes\n",
                sink.samples, audio_s, sink.chunks, sink.pieces, t_transcribe,
                wall_s > 0.0005 ? audio_s / wall_s : 0.0, out_len);
    }
    if (out_len > 0 && fwrite(text, 1, out_len, stdout) != out_len) {
        fprintf(stderr, "error writing stdout\n");
        tinytiro_free(text);
        free(sink.words);
        tinyasr_free(m);
        return 1;
    }
    if (opt.newline) fputc('\n', stdout);
    if (fflush(stdout) != 0) {
        fprintf(stderr, "error flushing stdout\n");
        tinytiro_free(text);
        free(sink.words);
        tinyasr_free(m);
        return 1;
    }
    tinytiro_free(text);
    free(sink.words);
    tinyasr_free(m);
    return 0;
}
