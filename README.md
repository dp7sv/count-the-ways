# Count the Ways

> How do I love thee? Let me count the ways.

Tiles a poem laid out one syllable per cell with polyominoes so that no word is split across pieces, and counts every way of doing it.
A 6x10 stanza (a sonnet's sestet) takes the 12 pentominoes; an 8x10 stanza (the octave) takes the 12 pentominoes plus the 5 tetrominoes.
A whole sonnet can also be tiled as one 14x10 board with two sets of pentominoes and one of tetrominoes, where pieces may cross from the octave into the sestet.

It runs two ways from the same Rust code:

- **In a browser**, as WebAssembly: the static site in `docs/`. Nothing to install, one core.
- **Natively**, as a command-line app that also serves the same page locally and counts on every core.

## Results

| Board | Tilings |
| --- | --- |
| blank 6x10, 12 pentominoes | 2339 |
| blank 8x10, 12 pentominoes + 5 tetrominoes | 3,386,001,688 |
| Browning, Sonnet 43, sestet (6x10) | 1254 (all in `results/browning-sestet.txt`) |
| Browning, Sonnet 43, octave (8x10) | 957,319 |
| Browning, Sonnet 43, whole sonnet | 1254 x 957,319 = 1,200,478,026 |

- Blank-board counts treat rotations and reflections of the board as one tiling. A poem is matched against all four, so the poem counts are out of 4 x the blank count.
- The blank 8x10 took 97 minutes on 12 threads with a 4 GB cache. `results/8x10.checkpoint` holds the count of each of its 39,741 subtrees.
- The octave count depends on how line 5 is read. The figure above takes it as `I love thee to the level of ev|ery|day’s`; `results/browning-line5.txt` has the counts for five other readings (160,838 to 7,064,396).

### Shakespeare's sonnets

`poems/shakespeare/` has all 154 laid out, and `results/shakespeare.tsv` says which can be tiled. Of the 151 that are fourteen lines of pentameter:

- 140 octaves have a tiling; the 11 that have none are 4, 7, 33, 35, 53, 66, 67, 116, 122, 125 and 147.
- 79 sestets have a tiling (median 5 tilings among those; Sonnet 42 has 866).
- 74 can be tiled as octave and sestet.
- 149 can be tiled as one 14x10 board, and so can the twelve-line Sonnet 126. Sonnets 66 and 67 cannot.

Sonnet 99 has fifteen lines and 145 is in tetrameter, so no set of pieces fits them.

## The page

1. Paste a poem and press **Guess syllables**, or pick one of the poems in `poems/` from the list above the layout. The guess appears as an editable layout in the notation below; the margin shows the cells in each line and flags lines that don't match their stanza.
2. **Show tilings** draws up to 12 different tilings, new ones on each press. Each can be downloaded as a colour SVG, a laser SVG, or the grid of piece letters.
3. **Count all tilings** counts every tiling of each stanza, with progress and a cancel button.

Tick **whole poem as one board** to tile all the stanzas together instead of one by one. Whole boards can be shown but not counted.

The text options redraw the tilings on show without searching again:

- **text**: word by word at one size, or fitted to each piece, where the words side by side on a piece are set as one phrase and sized and spaced to fill it.
- **font**: the list holds the browser's default families and the fonts found on the computer from a set of common ones; **other…** takes any installed font by name. A drawing opened elsewhere needs the same font there.
- **size**: a percentage of the usual size. For fitted text it is the largest size a phrase may reach.
- **cell size**: sets the shape of the cells in both drawings and the size of the laser one.

The laser SVG is sized in millimetres from the cell size (default 20 x 14 mm per cell): red 0.1 mm lines to cut along the piece edges, black text to engrave. Convert text to paths in the cutter software if needed. Fitted text is sized from estimated letter widths, so check a wide font before cutting.

The footer says whether the page is talking to the native app or running the solver in the browser. In the browser a sestet counts in about a second. The Browning octave took 18 minutes in Firefox on one core of a 2018 laptop, against 1 to 2 minutes for the native app on all twelve threads, so use the native app for octaves.

## Build

Needs a Rust toolchain (`rustup`).

    make build        # native app: target/release/count-the-ways
    make test
    make site         # WebAssembly build, copied to docs/count_the_ways.wasm
    make standalone   # count-the-ways.html: the page and solver in one file that opens straight from disk

`make site` needs `rustup target add wasm32-unknown-unknown`. The compiled `docs/count_the_ways.wasm` is committed so that `docs/` can be served as it is by any static host (GitHub Pages: Settings → Pages → `master`, `/docs`). It has to come from a web server; to use it from a file, build the standalone page.

The native build targets the local CPU (`.cargo/config.toml`).

## Commands

    count-the-ways serve     [--port N] [--threads N] [--memory MB]
    count-the-ways syllables <verse.txt> [--target N]
    count-the-ways solve     <poem.txt> [--seed N] [--html FILE] [--whole]
    count-the-ways count     <poem.txt | RxC> [--stanza N] [--threads N] [--memory MB] [--memo-left N] [--checkpoint FILE]
    count-the-ways list      <poem.txt | RxC> [--stanza N] [--threads N] --save FILE
    count-the-ways estimate  <poem.txt | RxC> [--stanza N] [--threads N] [--probes N]

- `serve` serves the page at http://127.0.0.1:8043/. It only listens on this machine.
- `syllables` prints the guessed layout for a file of plain verse, aiming for `--target` cells per line (default 10).
- `solve` prints the first tiling of each stanza and, with `--html`, writes a picture of the tiled poem. `--seed` shuffles the search so a different tiling comes out. `--whole` tiles the poem as one board; in its grid the second copy of a piece is marked with an apostrophe (`F'`). `--font`, `--text-size` (percent), `--fit` and `--cell` (cell height over width) set the picture's text as on the page.
- `count` counts every tiling. `--checkpoint` makes a long run resumable: rerun the same command to continue. `--memory` is the size of the counting cache in MB (default 2048).
- `list` writes every tiling to a file, one per line, as rows of piece letters (`FILNPTUVWXYZ` pentominoes, `iotsl` tetrominoes).
- `estimate` predicts the tiling count and search size from random probes, to see whether `count` is feasible. It is noisy and tends to come out low.

The target is a poem file or a blank board such as `6x10` or `8x10`.

## Poem files

One line of verse per line, a blank line between stanzas, `#` for comments. Every line of a stanza must have the same number of cells.

- Words are separated by spaces; each word is one cell unless split.
- `|` splits a word into cells: `can|dle|light` is three cells that must stay on one piece.
- `_` joins words into one cell: `to_the`.

See `poems/browning.txt`. Every `.txt` file under `poems/` is built into the app and offered on the page, titled by its first comment line up to the first full stop.

The sonnets in `poems/shakespeare/` take their text and syllables from the hand scansion at [pappubahry/scansion_stats](https://github.com/pappubahry/scansion_stats). A line with a feminine ending has eleven syllables, so its last two share the final cell.

## Syllable guessing

There is no pronunciation dictionary, only spelling rules plus a short table of exceptions in `src/syllables.rs`, so treat the output as a draft.

- Each word gets its usual reading and, where verse allows it, alternatives: merged vowels (`i|deal`), a dropped middle vowel (`ev|ery`, `wan|dering`), a dropped weak ending (`heaven`, `level`, `powers` as one cell) or a sounded `-ed`.
- For each line the readings are chosen to hit the target cell count using the least unusual alternatives. A line that still misses is left for you; it shows up flagged on the page.
- Where the `|` falls inside a word is cosmetic: only the number of cells matters to the solver.
- It never joins words into one cell (`to_the`, `we_are`); add those by hand.

## How it works

- The board is a bitmask with cells numbered along the shorter side. The search always covers the lowest empty cell, so the filled part stays a solid block with a ragged front.
- For each cell there is a table, keyed by which of 8 nearby cells are filled, listing the placements that have that cell as their lowest. Placements that would split a word are never put in the table.
- A placement is rejected if it leaves an empty cell with no empty neighbour.
- Counting caches the number of completions of a partial board in one shared hash table. Different arrangements of the same pieces over the same cells share an entry, which is where most of the speed comes from. Boards with fewer than `--memo-left` pieces unplaced (default 5) are too cheap to be worth a lookup. The table is lossy: a full slot is overwritten.
- On a blank board the X pentomino is confined to one quadrant, which removes the 4 symmetries of the rectangle.
- A whole poem is a different problem with its own search (`src/whole.rs`). It takes one or two sets of pentominoes plus up to two of tetrominoes, whichever fits the area (two and one for 14x10). It only looks for one tiling, so instead of sweeping the board in order it always fills the empty cell with the fewest placements left, which settles the long words while every piece is still available, and it restarts in a new random order when a search drags on.
- The cache only pays off when every thread shares it, and browser workers can't share one without cross-origin isolation headers that a plain static host doesn't send. So the WebAssembly build counts on a single worker with a cache of up to 512 MB.

## Layout

    src/solver.rs      search, counting, cache, checkpoints
    src/whole.rs       search for a tiling of a whole poem as one board
    src/syllables.rs   syllable guesser
    src/poem.rs        poem file parser
    src/render.rs      colour and laser SVG
    src/api.rs         what the page asks for, shared by both front ends
    src/wasm.rs        WebAssembly exports
    src/serve.rs       local HTTP server (native only)
    src/main.rs        command line (native only)
    docs/index.html    the page
    build.rs           bundles the poems in poems/ into the app

No dependencies beyond the Rust standard library.

## History

The puzzles come from UVA's Puzzle Poetry group, [puzzle poesis](https://bpasanek.github.io/puzzlepoesis/about.html). It began in the summer of 2017, when Neal Curtis and Brad Pasanek started cutting poems into puzzles, first from paper and then by laser from acrylic and wood. Pasanek matched sestets against the known solutions of the 6x10 pentomino problem; the octave, an 8x10 board of pentominoes and tetrominoes, proved much harder to compute.

In 2019 Nathan Brunelle brought the problem into the CS department as undergraduate capstone research. Kaan Katircioglu and I were his second set of capstone students on it. Our code (Java and Python, which counted the 2339 tilings of the 6x10 but could not reach the 8x10) is at https://github.com/dp7sv/Puzzle-Poetry.

This repository is a 2026 rewrite that finishes the job. Its 8x10 count agrees with the figure given on the group's site.
