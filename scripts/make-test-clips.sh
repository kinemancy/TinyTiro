#!/bin/bash
# Generates deterministic 16 kHz mono WAV test clips with macOS `say` + ffmpeg.
# Clips are synthetic speech (text -> voice), not recordings of the user.
# Output: tests/clips/{en-short,en-typical,en-long,fr-typical,tr-typical,es-typical,de-typical,it-typical,silence,very-short}.wav
# Existing files are kept unless --force is given.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/tests/clips"
FORCE=0
[ "${1:-}" = "--force" ] && FORCE=1
mkdir -p "$OUT"

TMP="$(mktemp -d "${TMPDIR:-/tmp}/tinytiro-clips.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

need_clip() { [ "$FORCE" -eq 1 ] || [ ! -s "$OUT/$1.wav" ]; }

synthesize() {
    local name="$1" voice="$2" rate="$3" text="$4"
    if ! need_clip "$name"; then echo "==> $name.wav already present"; return; fi
    local aiff="$TMP/$name.aiff"
    say -v "$voice" -r "$rate" -o "$aiff" "$text"
    ffmpeg -v error -y -i "$aiff" -ar 16000 -ac 1 -c:a pcm_s16le "$OUT/$name.wav"
    echo "==> $name.wav ($(du -h "$OUT/$name.wav" | cut -f1))"
}

EN_SHORT="The quick brown fox jumps over the lazy dog. Please remember to buy milk on your way home."

EN_TYPICAL="Good morning. I wanted to summarize the notes from yesterday's meeting before we get started. The team agreed to keep the current release schedule and focus on fixing the remaining accessibility issues first. We still need to confirm who will own the documentation update, and I will send a short follow-up email this afternoon with the details. Finally, please review the draft agenda for Thursday and add any topics you think we should discuss. We will keep the meeting to thirty minutes and send notes afterwards. Let me know if anything is missing from that plan."

EN_LONG="This is a longer dictation test designed to exercise paragraph handling as well as ordinary punctuation and capitalization. The weather this morning was cold but clear, so I walked to the office instead of taking the bus. Along the way I stopped at the bakery on the corner and bought two loaves of bread for the weekend. It was a small thing, but it made the start of the day feel much better.

After I arrived, I spent an hour reviewing the project plan and checking the remaining open questions. The main decision was to keep the user interface simple and predictable, with one global shortcut and a menu bar picker for the supported languages. We also agreed that every failure should be visible to the user, because a silent failure is much harder to diagnose than a clear notification. The second task was to measure memory use and latency on the actual machine rather than relying on estimates. That measurement will tell us whether keeping the model warm between utterances is reasonable while a large language model is also running.

In the afternoon, I met with two colleagues to walk through the test cases. We covered short phrases, long recordings with several paragraphs, and a few edge cases such as silence and very brief clips. The goal is to make sure that the right text is pasted into the active window, with no extra spaces or newlines added by the application. We finished the meeting with a short list of follow-up items and agreed to review the results again tomorrow morning.

Before closing the day, I wrote down a few reminders for the rest of the week. On Wednesday I need to check the backup routine and confirm that the archive can be restored without any special tools. On Thursday there is a short design review, and I should bring the latest screenshots as well as the list of open bugs. Friday is reserved for writing documentation and cleaning up the repository so that someone else could build the project from scratch by following the instructions. I also want to test the installer one more time on a clean account to make sure that no hidden configuration is required."

FR_TYPICAL="Bonjour, je voulais tester la reconnaissance vocale en français. Aujourd'hui, il fait beau et nous avons prévu une promenade dans le parc après le déjeuner. Merci de me rappeler d'acheter du pain et de l'eau avant de rentrer à la maison. N'oublie pas de fermer la fenêtre avant de partir, car il va pleuvoir ce soir. Ce message contient plusieurs phrases pour vérifier la ponctuation et la précision de la transcription."

TR_TYPICAL="Merhaba, Türkçe konuşma tanımayı test etmek istiyorum. Bugün hava çok güzel ve öğle yemeğinden sonra parkta yürüyüş yapmayı planlıyoruz. Eve dönmeden önce ekmek ve su almayı hatırlatır mısın? Bu kayıt noktalama işaretlerini ve yazım doğruluğunu kontrol etmek için birkaç cümle içeriyor."

ES_TYPICAL="Buenos días, quería probar el reconocimiento de voz en español. Hoy hace muy buen tiempo y después del almuerzo vamos a dar un paseo por el parque. Por favor, recuérdame comprar pan y agua antes de volver a casa. No olvides cerrar la ventana antes de salir, porque esta noche va a llover. Este mensaje contiene varias frases para comprobar la puntuación y la precisión de la transcripción."

DE_TYPICAL="Guten Morgen, ich möchte die Spracherkennung auf Deutsch ausprobieren. Heute ist das Wetter sehr schön und nach dem Mittagessen wollen wir im Park spazieren gehen. Bitte erinnere mich daran, vor der Heimkehr Brot und Wasser zu kaufen. Vergiss nicht, das Fenster zu schließen, bevor du gehst, denn heute Abend wird es regnen. Diese Aufnahme enthält mehrere Sätze, um Zeichensetzung und Genauigkeit der Transkription zu prüfen."

IT_TYPICAL="Buongiorno, volevo provare il riconoscimento vocale in italiano. Oggi il tempo è molto bello e dopo pranzo abbiamo intenzione di fare una passeggiata nel parco. Per favore, ricordami di comprare pane e acqua prima di tornare a casa. Non dimenticare di chiudere la finestra prima di uscire, perché stasera pioverà. Questa registrazione contiene alcune frasi per verificare la punteggiatura e la precisione della trascrizione."

synthesize en-short "Samantha" 170 "$EN_SHORT"
synthesize en-typical "Samantha" 170 "$EN_TYPICAL"
synthesize en-long "Samantha" 170 "$EN_LONG"
synthesize fr-typical "Thomas" 165 "$FR_TYPICAL"
synthesize tr-typical "Yelda" 160 "$TR_TYPICAL"
synthesize es-typical "Mónica" 165 "$ES_TYPICAL"
synthesize de-typical "Anna" 165 "$DE_TYPICAL"
synthesize it-typical "Alice" 165 "$IT_TYPICAL"

if need_clip silence; then
    ffmpeg -v error -y -f lavfi -i anullsrc=r=16000:cl=mono -t 3 -c:a pcm_s16le "$OUT/silence.wav"
    echo "==> silence.wav (3.0 s)"
fi
if need_clip very-short; then
    local_tmp="$TMP/very-short.aiff"
    say -v Samantha -r 170 -o "$local_tmp" "Hello there"
    ffmpeg -v error -y -i "$local_tmp" -t 0.2 -ar 16000 -ac 1 -c:a pcm_s16le "$OUT/very-short.wav"
    echo "==> very-short.wav (0.2 s)"
fi

echo "==> Durations:"
for f in "$OUT"/*.wav; do
    dur=$(ffprobe -v error -show_entries format=duration -of default=nw=1:nk=1 "$f")
    printf '    %-20s %s s\n' "$(basename "$f")" "$dur"
done
