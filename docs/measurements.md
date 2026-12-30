# Measurements

Measured on an Apple silicon Mac (Mac mini M4, 4 performance + 6 efficiency cores,
24 GB RAM), macOS 27.3.1, with tinyasr v10 at pinned commit
`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`. The app uses 4 threads
(`hw.perflevel0.physicalcpu = 4`) and `tinypar.tpar` paragraphing. All test clips are
synthetic 16 kHz mono speech; set `TINYTIRO_MODEL_DIR` to the directory containing the
downloaded `.tzf`, `silero_vad.onnx`, and `tinypar.tpar` files to reproduce the numbers.

```bash
MODELS="${TINYTIRO_MODEL_DIR:-$HOME/Library/Application Support/TinyTiro/models}"
ffmpeg -v error -i tests/clips/en-typical.wav -f f32le -ac 1 -ar 16000 - \
  | /usr/bin/time -l build/tinyasr-cli --lang en \
      --model "$MODELS/en-ru-uk.tzf" \
      --vad "$MODELS/silero_vad.onnx" \
      --para "$MODELS/tinypar.tpar" --threads 4 >/dev/null
/usr/bin/time -l build/TinyTiro.app/Contents/MacOS/TinyTiro \
  --transcribe-raw build/measure/en-typical.f32le --lang en --repeat 3 >/dev/null
```

`tinyasr-cli` reports load time and transcribe time on stderr; `/usr/bin/time -l` reports
`maximum resident set size`. `TINYTIRO_DEBUG=1` prints app pipeline timings (no transcript
text). Measurement artifacts belong under `build/`.

## CLI on files

### Synthetic clips (explicit `--lang`, `--para`, 4 threads)

| Clip | Lang (pack) | Audio | Model load | Transcribe | Speed | Out bytes | Peak RSS (`maximum resident set size`) |
|---|---|---:|---:|---:|---:|---:|---:|
| `en-short.wav` | en (`en-ru-uk`) | 5.18 s | 68.1 ms | 54 ms | 95.7× realtime | 91 | 91,734,016 B (87.5 MiB) |
| `en-typical.wav` | en (`en-ru-uk`) | 30.25 s | 67.9 ms | 236 ms | 128.2× realtime | 564 | 186,531,840 B (177.9 MiB) |
| `en-long.wav` | en (`en-ru-uk`) | 113.82 s | 68.0 ms | 884 ms | 128.7× realtime | 2,114 | 243,728,384 B (232.4 MiB) |
| `fr-typical.wav` | fr (`fr-de`) | 23.76 s | 69.9 ms | 186 ms | 127.6× realtime | 428 | 184,025,088 B (175.5 MiB) |
| `tr-typical.wav` | tr (`tr-az`) | 20.31 s | 68.2 ms | 180 ms | 113.1× realtime | 319 | 179,716,096 B (171.4 MiB) |

Model-only load/inspect (`tinyasr-cli --probe`):

| Pack | Languages reported | Wall | Peak RSS |
|---|---|---:|---:|
| `en-ru-uk.tzf` | `en ru uk` | 0.07 s | 61,456,384 B (58.6 MiB) |
| `fr-de.tzf` | `fr de` | 0.06 s | 58,785,792 B (56.1 MiB) |
| `tr-az.tzf` | `tr az` | 0.06 s | 59,244,544 B (56.5 MiB) |

Transcript quality:

- EN short/typical/long are verbatim (including punctuation); `tinypar` inserted paragraph
  breaks on the 30 s and 114 s clips. `en-long` produced 7 pieces with `\n\n` between
  paragraphs, preserved by the shared join rule. One engine-level artifact appeared on
  `en-long`: the emitted word JSON contained the single token `"capitalization.The"`
  (tinyasr output, not a join bug).
- FR and TR synthetic clips are accurate (TR had one lexical variant `yazın` vs `yazım`
  in the source text; expected files record tinyasr's exact output).
- `silence.wav` (3.0 s) and `very-short.wav` (0.2 s) produce 0 pieces / 0 bytes and exit 0.

**Memory note (RSS):** model load alone is 56–59 MiB, but tinyasr's working memory during
transcription scales with utterance length, so peak RSS is 87.5 MiB for 5 s, 171–178 MiB
for 20–30 s, and 232 MiB for 114 s. Decode speed remains comfortably real-time
(30 s: 0.24 s; 114 s: 0.88 s).

## App pipeline (headless, same `TranscriptionService`)

The app binary's `--transcribe-raw` mode uses the exact warm-model path as the menu-bar
app. It adds the Swift runtime and joins all pieces before a single UTF-8 conversion.

| Case | Audio | Peak RSS | Wall (process) | Notes |
|---|---:|---:|---:|---|
| 3× `en-short` warm | 3 × 5.18 s | 100,941,824 B (96.3 MiB) | 0.23 s | load #1 ~80–100 ms, then ~50–60 ms/utterance |
| 3× `en-typical` warm | 3 × 30.25 s | 195,903,488 B (186.8 MiB) | 0.75 s | warm 30 s utterance ~231–253 ms (~120–131×) |
| 1× `en-long` | 113.82 s | 270,778,368 B (258.2 MiB) | 0.96 s | warm ~867–886 ms (~128–131×) |
| en → fr → tr → en switch (in one process) | short/24/20/30 s | 201,310,208 B (192.0 MiB) | 5.75 s incl. 4 s hold | 4 loads, 4 unloads; each unload precedes next load |

Steady-state warm RSS measured with `ps -o rss` during `--hold` after the audio buffer is
released:

| State | RSS |
|---|---:|
| Menu-bar app launched, model not loaded (idle) | ~49,040 KiB (47.9 MiB) |
| Warm after one 5.18 s utterance | 96,640 KiB (94.4 MiB) |
| Warm after one 30.25 s utterance | 190,544 KiB (186.1 MiB) |
| Warm after one 113.82 s utterance | 257,744 KiB (251.7 MiB) |
| Warm after two 113.82 s utterances | 256,064 KiB (250.1 MiB) — plateaus, does not grow per utterance |

The high-water mark persists because tinyasr/allocator retains working buffers sized by the
longest utterance since load; it does not grow with repeated utterances. Language switches
free the old model before loading the new one (confirmed by ordered debug logs and at most
one `tinyasr_models*` in the source).

## Under concurrent local LLM load

Server: a local 30B-parameter model served by `llama-server` 1.2.0-dev with 131k/262k
context, quantized KV cache, flash attention enabled, and a single parallel slot.

Throughput probe: `/v1/chat/completions`, `max_tokens=64`, `temperature=0`,
`cache_prompt=false`, 167 prompt tokens; timings from llama-server's `timings` field.
"During" runs overlapped the request with TinyTiro transcribing three 30.25 s and three
113.82 s utterances back-to-back in one warm process (6 utterances, ~3.6 s of transcription
inside a 5 s warm hold).

| Context | Phase | Predicted tok/s | Prompt tok/s | llama-server RSS | System free | Swap used |
|---|---|---:|---:|---:|---:|---:|
| 131k | Baseline (3 runs avg) | 7.680 (7.64–7.70) | 51.10 | 13,268,240 KiB (12.65 GiB) | 39% | 926.12 MiB |
| 131k | During TinyTiro | 7.647 | 50.41 | 13,268,240 KiB | — | — |
| 131k | After (2 runs avg) | 7.669 | 51.03 | 13,268,256 KiB | 39% | 926.12 MiB |
| 262k | Baseline (3 runs avg) | 7.681 (7.63–7.71) | 51.08 | 14,404,336 KiB (13.74 GiB) | 34% | 926.12 MiB |
| 262k | During TinyTiro | 7.647 | 48.81 | 14,404,368 KiB | — | — |
| 262k | After (2 runs avg) | 7.639 | 49.47 | 14,404,368 KiB | 34% | 926.12 MiB |

- Throughput change during dictation: −0.4% predicted tokens/s in both configurations
  (within run-to-run noise); prompt processing −1.3% at 131k / −4.4% at 262k during the
  overlap window, back to baseline after.
- Swap used (926.12 MiB, pre-existing) did not change before/during/after; system free
  memory returned to 39% (131k) / 34% (262k) after each run.
- TinyTiro under load (131k): peak RSS 271,974,400 B (259.4 MiB, `/usr/bin/time -l`);
  30 s utterances 241–355 ms (85–125× realtime), 114 s utterances 913–932 ms
  (122–125× realtime).
- TinyTiro under load (262k): peak RSS 265,125,888 B (252.8 MiB); 30 s 241–355 ms,
  114 s 959–968 ms (117–119× realtime).
- Language switching under load (`en → fr → tr → en`, 8 utterances, 4 s hold) ran
  concurrently with a 64-token completion: 7.691 predicted tok/s, peak RSS 192.0 MiB.
  Debug log order was `unloaded en → loaded fr → unloaded fr → loaded tr → unloaded tr →
  loaded en → unloaded en` at shutdown; exactly 3 swaps, one pack at a time.

**Warm-cache decision:** warm residency is not too heavy alongside a 30B local model on a
24 GB machine (no swap or throughput impact at either context size). The default remains
one warm active pack. A `keepModelWarm=false` per-utterance unload fallback was therefore
not added; it remains a small future option if lower idle memory is ever preferred over
zero-load latency.
