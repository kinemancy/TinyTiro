#include "tinyasr_join.h"

#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    char *data;
    size_t len;
    size_t cap;
} Buf;

static int buf_reserve(Buf *b, size_t extra) {
    if (b->len + extra + 1 <= b->cap) return 1;
    size_t cap = b->cap ? b->cap : 256;
    while (cap < b->len + extra + 1) {
        if (cap > SIZE_MAX / 2) return 0;
        cap *= 2;
    }
    char *p = realloc(b->data, cap);
    if (!p) return 0;
    b->data = p;
    b->cap = cap;
    return 1;
}

static int buf_append(Buf *b, const char *s, size_t n) {
    if (!buf_reserve(b, n)) return 0;
    if (n) memcpy(b->data + b->len, s, n);
    b->len += n;
    b->data[b->len] = '\0';
    return 1;
}

static int buf_append_char(Buf *b, char c) {
    return buf_append(b, &c, 1);
}

static void set_err(char *err, size_t err_len, const char *fmt, ...) {
    if (!err || err_len == 0) return;
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(err, err_len, fmt, ap);
    va_end(ap);
}

typedef struct {
    const char *p;
    const char *end;
    char *err;
    size_t err_len;
    int failed;
} Parser;

static void fail(Parser *ps, const char *msg) {
    if (!ps->failed) {
        ps->failed = 1;
        set_err(ps->err, ps->err_len, "%s", msg);
    }
}

static void skip_ws(Parser *ps) {
    while (ps->p < ps->end) {
        char c = *ps->p;
        if (c == ' ' || c == '\t' || c == '\r' || c == '\n') {
            ps->p++;
        } else {
            break;
        }
    }
}

static int hex_val(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static int parse_hex4(Parser *ps, uint32_t *out) {
    if (ps->end - ps->p < 4) {
        fail(ps, "truncated \\u escape");
        return 0;
    }
    uint32_t v = 0;
    for (int i = 0; i < 4; i++) {
        int h = hex_val(ps->p[i]);
        if (h < 0) {
            fail(ps, "invalid \\u escape");
            return 0;
        }
        v = (v << 4) | (uint32_t)h;
    }
    ps->p += 4;
    *out = v;
    return 1;
}

static int append_utf8(Buf *b, uint32_t cp) {
    char tmp[4];
    size_t n = 0;
    if (cp <= 0x7F) {
        tmp[0] = (char)cp;
        n = 1;
    } else if (cp <= 0x7FF) {
        tmp[0] = (char)(0xC0 | (cp >> 6));
        tmp[1] = (char)(0x80 | (cp & 0x3F));
        n = 2;
    } else if (cp <= 0xFFFF) {
        tmp[0] = (char)(0xE0 | (cp >> 12));
        tmp[1] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[2] = (char)(0x80 | (cp & 0x3F));
        n = 3;
    } else if (cp <= 0x10FFFF) {
        tmp[0] = (char)(0xF0 | (cp >> 18));
        tmp[1] = (char)(0x80 | ((cp >> 12) & 0x3F));
        tmp[2] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[3] = (char)(0x80 | (cp & 0x3F));
        n = 4;
    } else {
        return 0;
    }
    return buf_append(b, tmp, n);
}

/* Parses a JSON string. If out != NULL the decoded UTF-8 bytes are appended to it. */
static int parse_string(Parser *ps, Buf *out) {
    skip_ws(ps);
    if (ps->p >= ps->end || *ps->p != '"') {
        fail(ps, "expected JSON string");
        return 0;
    }
    ps->p++;
    while (ps->p < ps->end) {
        unsigned char c = (unsigned char)*ps->p++;
        if (c == '"') return 1;
        if (c < 0x20) {
            fail(ps, "unescaped control character in string");
            return 0;
        }
        if (c != '\\') {
            if (out && !buf_append_char(out, (char)c)) {
                fail(ps, "out of memory");
                return 0;
            }
            continue;
        }
        if (ps->p >= ps->end) {
            fail(ps, "truncated escape in string");
            return 0;
        }
        char e = *ps->p++;
        char decoded = 0;
        switch (e) {
            case '"': decoded = '"'; break;
            case '\\': decoded = '\\'; break;
            case '/': decoded = '/'; break;
            case 'b': decoded = '\b'; break;
            case 'f': decoded = '\f'; break;
            case 'n': decoded = '\n'; break;
            case 'r': decoded = '\r'; break;
            case 't': decoded = '\t'; break;
            case 'u': {
                uint32_t cp = 0;
                if (!parse_hex4(ps, &cp)) return 0;
                if (cp >= 0xD800 && cp <= 0xDBFF) {
                    if (ps->end - ps->p >= 2 && ps->p[0] == '\\' && ps->p[1] == 'u') {
                        ps->p += 2;
                        uint32_t lo = 0;
                        if (!parse_hex4(ps, &lo)) return 0;
                        if (lo < 0xDC00 || lo > 0xDFFF) {
                            fail(ps, "invalid low surrogate");
                            return 0;
                        }
                        cp = 0x10000 + (((cp - 0xD800) << 10) | (lo - 0xDC00));
                    } else {
                        fail(ps, "missing low surrogate");
                        return 0;
                    }
                } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
                    fail(ps, "unexpected low surrogate");
                    return 0;
                }
                if (out && !append_utf8(out, cp)) {
                    fail(ps, "out of memory");
                    return 0;
                }
                continue;
            }
            default:
                fail(ps, "invalid escape in string");
                return 0;
        }
        if (out && !buf_append_char(out, decoded)) {
            fail(ps, "out of memory");
            return 0;
        }
    }
    fail(ps, "unterminated JSON string");
    return 0;
}

static int parse_value(Parser *ps, int depth);

static int parse_literal(Parser *ps, const char *lit) {
    size_t n = strlen(lit);
    if ((size_t)(ps->end - ps->p) < n || memcmp(ps->p, lit, n) != 0) {
        fail(ps, "invalid JSON literal");
        return 0;
    }
    ps->p += n;
    return 1;
}

static int parse_number(Parser *ps) {
    const char *start = ps->p;
    if (ps->p < ps->end && *ps->p == '-') ps->p++;
    if (ps->p >= ps->end || *ps->p < '0' || *ps->p > '9') {
        fail(ps, "invalid JSON number");
        return 0;
    }
    if (*ps->p == '0') {
        ps->p++;
    } else {
        while (ps->p < ps->end && *ps->p >= '0' && *ps->p <= '9') ps->p++;
    }
    if (ps->p < ps->end && *ps->p == '.') {
        ps->p++;
        if (ps->p >= ps->end || *ps->p < '0' || *ps->p > '9') {
            fail(ps, "invalid JSON number fraction");
            return 0;
        }
        while (ps->p < ps->end && *ps->p >= '0' && *ps->p <= '9') ps->p++;
    }
    if (ps->p < ps->end && (*ps->p == 'e' || *ps->p == 'E')) {
        ps->p++;
        if (ps->p < ps->end && (*ps->p == '+' || *ps->p == '-')) ps->p++;
        if (ps->p >= ps->end || *ps->p < '0' || *ps->p > '9') {
            fail(ps, "invalid JSON number exponent");
            return 0;
        }
        while (ps->p < ps->end && *ps->p >= '0' && *ps->p <= '9') ps->p++;
    }
    return ps->p > start;
}

static int parse_array(Parser *ps, int depth) {
    if (depth > 64) {
        fail(ps, "JSON nesting too deep");
        return 0;
    }
    ps->p++; /* '[' */
    skip_ws(ps);
    if (ps->p < ps->end && *ps->p == ']') {
        ps->p++;
        return 1;
    }
    for (;;) {
        if (!parse_value(ps, depth + 1)) return 0;
        skip_ws(ps);
        if (ps->p < ps->end && *ps->p == ',') {
            ps->p++;
            continue;
        }
        if (ps->p < ps->end && *ps->p == ']') {
            ps->p++;
            return 1;
        }
        fail(ps, "expected ',' or ']' in array");
        return 0;
    }
}

static int parse_object_skip(Parser *ps, int depth) {
    if (depth > 64) {
        fail(ps, "JSON nesting too deep");
        return 0;
    }
    ps->p++; /* '{' */
    skip_ws(ps);
    if (ps->p < ps->end && *ps->p == '}') {
        ps->p++;
        return 1;
    }
    for (;;) {
        if (!parse_string(ps, NULL)) return 0;
        skip_ws(ps);
        if (ps->p >= ps->end || *ps->p != ':') {
            fail(ps, "expected ':' in object");
            return 0;
        }
        ps->p++;
        if (!parse_value(ps, depth + 1)) return 0;
        skip_ws(ps);
        if (ps->p < ps->end && *ps->p == ',') {
            ps->p++;
            continue;
        }
        if (ps->p < ps->end && *ps->p == '}') {
            ps->p++;
            return 1;
        }
        fail(ps, "expected ',' or '}' in object");
        return 0;
    }
}

static int parse_value(Parser *ps, int depth) {
    skip_ws(ps);
    if (ps->p >= ps->end) {
        fail(ps, "unexpected end of JSON");
        return 0;
    }
    switch (*ps->p) {
        case '"': return parse_string(ps, NULL);
        case '[': return parse_array(ps, depth);
        case '{': return parse_object_skip(ps, depth);
        case 't': return parse_literal(ps, "true");
        case 'f': return parse_literal(ps, "false");
        case 'n': return parse_literal(ps, "null");
        default: return parse_number(ps);
    }
}

static int parse_word(Parser *ps, Buf *text, int *has_text, int *join) {
    skip_ws(ps);
    if (ps->p >= ps->end || *ps->p != '{') {
        fail(ps, "expected word object");
        return 0;
    }
    ps->p++;
    *has_text = 0;
    *join = 0;
    text->len = 0;
    if (text->data) text->data[0] = '\0';
    skip_ws(ps);
    if (ps->p < ps->end && *ps->p == '}') {
        fail(ps, "word object is missing \"text\"");
        return 0;
    }
    for (;;) {
        Buf key = {0};
        if (!parse_string(ps, &key)) {
            free(key.data);
            return 0;
        }
        skip_ws(ps);
        if (ps->p >= ps->end || *ps->p != ':') {
            free(key.data);
            fail(ps, "expected ':' in word object");
            return 0;
        }
        ps->p++;
        skip_ws(ps);
        if (key.data && strcmp(key.data, "text") == 0) {
            if (!parse_string(ps, text)) {
                free(key.data);
                return 0;
            }
            *has_text = 1;
        } else if (key.data && strcmp(key.data, "join") == 0) {
            if (ps->p < ps->end && (size_t)(ps->end - ps->p) >= 4 && memcmp(ps->p, "true", 4) == 0) {
                ps->p += 4;
                *join = 1;
            } else if (ps->p < ps->end && (size_t)(ps->end - ps->p) >= 5 && memcmp(ps->p, "false", 5) == 0) {
                ps->p += 5;
                *join = 0;
            } else {
                free(key.data);
                fail(ps, "\"join\" must be a boolean");
                return 0;
            }
        } else {
            if (!parse_value(ps, 1)) {
                free(key.data);
                return 0;
            }
        }
        free(key.data);
        skip_ws(ps);
        if (ps->p < ps->end && *ps->p == ',') {
            ps->p++;
            continue;
        }
        if (ps->p < ps->end && *ps->p == '}') {
            ps->p++;
            break;
        }
        fail(ps, "expected ',' or '}' in word object");
        return 0;
    }
    if (!*has_text) {
        fail(ps, "word object is missing \"text\"");
        return 0;
    }
    return 1;
}

char *tinytiro_join_words_json(const char *json, size_t json_len, size_t *out_len,
                              char *err, size_t err_len) {
    if (out_len) *out_len = 0;
    if (!json) {
        set_err(err, err_len, "NULL JSON input");
        return NULL;
    }
    Parser ps = {json, json + json_len, err, err_len, 0};
    Buf out = {0};
    Buf text = {0};
    if (!buf_reserve(&out, 16)) {
        set_err(err, err_len, "out of memory");
        return NULL;
    }
    out.len = 0;
    out.data[0] = '\0';

    skip_ws(&ps);
    if (ps.p >= ps.end || *ps.p != '[') {
        set_err(err, err_len, "expected JSON array of words");
        free(out.data);
        return NULL;
    }
    ps.p++;
    skip_ws(&ps);
    if (ps.failed) goto fail;
    if (ps.p < ps.end && *ps.p == ']') {
        ps.p++;
    } else {
        int first = 1;
        for (;;) {
            int has_text = 0, join = 0;
            if (!parse_word(&ps, &text, &has_text, &join)) goto fail;
            if (!first && !join) {
                if (!buf_append_char(&out, ' ')) {
                    fail(&ps, "out of memory");
                    goto fail;
                }
            }
            if (text.len > 0 && !buf_append(&out, text.data, text.len)) {
                fail(&ps, "out of memory");
                goto fail;
            }
            first = 0;
            skip_ws(&ps);
            if (ps.p < ps.end && *ps.p == ',') {
                ps.p++;
                continue;
            }
            if (ps.p < ps.end && *ps.p == ']') {
                ps.p++;
                break;
            }
            fail(&ps, "expected ',' or ']' after word");
            goto fail;
        }
    }
    skip_ws(&ps);
    if (ps.p != ps.end) {
        fail(&ps, "trailing data after JSON array");
        goto fail;
    }
    free(text.data);
    if (out_len) *out_len = out.len;
    return out.data;

fail:
    free(text.data);
    free(out.data);
    return NULL;
}

void tinytiro_free(void *ptr) {
    free(ptr);
}
