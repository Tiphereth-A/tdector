## Reading the Epigraph sample

Load [epigraph.json](epigraph.json) with [epigraph.otf](epigraph.otf) and read each segment from right to left, including the syllables in a word and the digits in a number. For example, the [statue inscription](https://images.steamusercontent.com/ugc/11924678144676496/A30DFE88F43A4ACA8FB7FDE9FEDF3EF92959EF95/) shows **RI** on the left and **NA** on the right for *Nari*. Likewise, [Tablet α](https://images.steamusercontent.com/ugc/11924678144677128/1F9E3EEFF8FE33646386261CF39C6C77EA469527/) shows the digits of 3154 as **4 5 1 3** from left to right.

The font uses private-use characters, which ordinary text layout treats as left-to-right. Both the project and [epigraph.txt](epigraph.txt) store words and base glyphs in visual order. Enter the leftmost syllable or digit first and separate words with spaces. Each formation rule appends the grammatical attribute (U+F0000–U+F0006) to the end of the word. The font centers the mark over the preceding syllables or digits (U+F0007–U+F0040).

To rebuild the font from [NewNariSans.sfd](NewNariSans.sfd), run this from the repository root with FontForge's Python module installed.

```sh
python -c "import fontforge; fontforge.open('sample/NewNariSans.sfd').generate('sample/epigraph.otf', flags=('opentype',))"
```

## Regenerate screenshots

[generate_screenshots.py](generate_screenshots.py) regenerates `epigraph.png` and `ginger.png` using the current GUI. This single script requires Python 3.9 or later, uses only the standard library, and needs a working graphical desktop.

From the repository root, build the GUI-enabled CLI:

```text
cargo build --locked --release -p tdector-cli --features gui-control --target-dir target/gui-control
```

On macOS or Linux:

```bash
python3 sample/generate_screenshots.py --tdector ./target/gui-control/release/tdector
```

On Windows:

```powershell
py -3 sample/generate_screenshots.py --tdector ./target/gui-control/release/tdector.exe
```

Use `python` instead of `py -3` if that is how Python is installed. If the GUI-enabled `tdector` is on `PATH`, omit `--tdector`. The generator locates sample files relative to its own location; a supplied executable path is relative to your current directory.

The generator arranges each sample, captures its rendered framebuffer, and closes its GUI session. It overwrites the two PNG files only after both captures succeed; a failed capture leaves the existing images in place. The sample project files remain unchanged. The compositions use logical client sizes of 1280 × 960 for Epigraph and 1520 × 1000 for Ginger, so output pixel dimensions and font rendering vary with display DPI and platform. See the [GUI-control guide](../docs/gui-control.md#readme-reproduction) for display constraints and composition details.

## Import the Ginger text

From the repository root, use [ginger.rhai](ginger.rhai) for both input files.

```bash
tdector new --sentences sample/ginger.txt --dictionary sample/ginger-dict.txt --tokenizer sample/ginger.rhai -o ginger-new.json
tdector -p ginger-new.json lookup ji --kind headword --all --json
tdector -p ginger-new.json lookup ji --kind usage --all --json
```

The script splits text on whitespace and marks sentence-final periods as separators. In the tab-separated dictionary it keeps the part-of-speech abbreviation intact and splits six joined forms. In `ehu k. ehut ji.`, the abbreviation is `[0, "k."]` and the last two items are `[0, "ji"]` and `[1, "."]`. The final period belongs to the row. Both `ji.` and `ji` share one vocabulary entry.

In the `aappaa` entry, the periods after `lela`, `asj` and `hji` are saved as `"separators": {"3": ". ", "6": ". ", "15": "."}`. The first two separators include the space before the next sentence. Token indices start at zero with the dictionary keyword.

The imported text matches all 13 sentences and 1,281 dictionary meanings in [ginger.json](ginger.json), including the two headword matches and 317 usage matches for `ji`. Open the JSON for the annotations and formation rules.

## Acknowledgments

[ginger.txt](ginger.txt), [ginger-dict.txt](ginger-dict.txt), and their translations come from:

- https://discord.com/channels/1201585304964976820/1293941074464735262/1355309770264936549
- https://discord.com/channels/1201585304964976820/1293941074464735262/1355308821056192802
- https://github.com/DesiQuintans/gingergame
- https://github.com/jcoglan/ginger/blob/main/translations.txt
- https://github.com/kai-tk/Ginger

The [Epigraph transcription](epigraph.txt) and its translations are based on these Steam guides.

- https://steamcommunity.com/sharedfiles/filedetails/?id=3428231195
- https://steamcommunity.com/sharedfiles/filedetails/?id=3171688772

[epigraph.otf](epigraph.otf) is made by myself using FontForge, you can access the source file in [NewNariSans.sfd](NewNariSans.sfd).
