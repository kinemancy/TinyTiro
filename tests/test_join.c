#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "tinyasr_join.h"

static int failures = 0;

static void expect_ok(const char *name, const char *json, const char *want) {
    char err[256] = {0};
    size_t len = 0;
    char *got = tinytiro_join_words_json(json, strlen(json), &len, err, sizeof err);
    if (!got) {
        fprintf(stderr, "FAIL %s: unexpected error: %s\n", name, err);
        failures++;
        return;
    }
    if (len != strlen(want) || memcmp(got, want, len) != 0) {
        fprintf(stderr, "FAIL %s:\n  want [%s] (%zu bytes)\n  got  [%s] (%zu bytes)\n",
                name, want, strlen(want), got, len);
        failures++;
    } else {
        printf("ok   %s\n", name);
    }
    tinytiro_free(got);
}

static void expect_error(const char *name, const char *json) {
    char err[256] = {0};
    size_t len = 123;
    char *got = tinytiro_join_words_json(json, strlen(json), &len, err, sizeof err);
    if (got) {
        fprintf(stderr, "FAIL %s: expected error, got [%s]\n", name, got);
        failures++;
        tinytiro_free(got);
        return;
    }
    if (len != 0 || err[0] == '\0') {
        fprintf(stderr, "FAIL %s: error path did not fill err/out_len\n", name);
        failures++;
        return;
    }
    printf("ok   %s (rejected: %s)\n", name, err);
}

int main(void) {
    expect_ok("empty array", "[]", "");
    expect_ok("single word",
              "[{\"text\":\"Hello\",\"start\":0.00,\"end\":1.00}]", "Hello");
    expect_ok("plain space between words",
              "[{\"text\":\"Hello,\",\"start\":0.00,\"end\":1.00},"
              "{\"text\":\"world\",\"start\":1.00,\"end\":2.00}]",
              "Hello, world");
    expect_ok("join true concatenates",
              "[{\"text\":\"Hello\"},{\"text\":\",\",\"join\":true},{\"text\":\"world\"}]",
              "Hello, world");
    expect_ok("join false explicit",
              "[{\"text\":\"a\",\"join\":false},{\"text\":\"b\",\"join\":false}]",
              "a b");
    expect_ok("join true on first word has no effect",
              "[{\"text\":\"a\",\"join\":true},{\"text\":\"b\"}]",
              "a b");
    expect_ok("newline marker and next word join",
              "[{\"text\":\"First.\"},{\"text\":\"\\n\",\"join\":true},"
              "{\"text\":\"Second\",\"join\":true},{\"text\":\"sentence.\"}]",
              "First.\nSecond sentence.");
    expect_ok("double newline paragraph",
              "[{\"text\":\"One.\"},{\"text\":\"\\n\\n\",\"join\":true},"
              "{\"text\":\"Two\",\"join\":true},{\"text\":\"starts.\"}]",
              "One.\n\nTwo starts.");
    expect_ok("escapes and unicode",
              "[{\"text\":\"hi\\u0009\\\"\\\\\\n\",\"join\":true},"
              "{\"text\":\"caf\\u00e9\"},{\"text\":\"\\ud83d\\ude00\",\"join\":true}]",
              "hi\t\"\\\n caf\xc3\xa9\xf0\x9f\x98\x80");
    expect_ok("unknown fields skipped",
              "[{\"text\":\"a\",\"start\":0,\"end\":1,"
              "\"meta\":{\"x\":[1,2,true,null]},\"join\":false},"
              "{\"text\":\"b\",\"nested\":[{\"text\":\"no\"}]}]",
              "a b");
    expect_ok("whitespace tolerated",
              " [ { \"text\" : \"a\" } , { \"text\" : \"b\" , \"join\" : true } ] ",
              "ab");
    expect_ok("empty text with join",
              "[{\"text\":\"a\"},{\"text\":\"\",\"join\":true},{\"text\":\"b\",\"join\":true}]",
              "ab");

    expect_error("not an array", "{\"text\":\"a\"}");
    expect_error("truncated object", "[{\"text\":\"a\"");
    expect_error("missing text", "[{\"start\":0}]");
    expect_error("join not bool", "[{\"text\":\"a\",\"join\":1}]");
    expect_error("trailing data", "[{\"text\":\"a\"}] x");
    expect_error("invalid escape", "[{\"text\":\"\\q\"}]");
    expect_error("lone high surrogate", "[{\"text\":\"\\ud83d\"}]");

    if (failures) {
        fprintf(stderr, "%d join test(s) failed\n", failures);
        return 1;
    }
    printf("All join tests passed.\n");
    return 0;
}
