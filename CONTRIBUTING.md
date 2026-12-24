# Contributing

Pull requests, bug reports and questions are welcome, in English, Russian or Ukrainian. For a small fix just open a pull request. For something large open an issue first, so that you don't spend an evening on what won't fit.

BudsBar does one thing: it tells whether the headphones will last. It has to stay small, so an idea that brings a dependency, a background service or a new window will most likely get a "no".

## Start

1. Install [rustup](https://rustup.rs) and the toolchain. Visual Studio and the Windows SDK are not needed.

       rustup toolchain install stable-x86_64-pc-windows-gnullvm --profile minimal --component clippy,rustfmt

2. Run the program with fake headphones:

       cargo run --example demo -- "Galaxy Buds2 Pro" 82 81 worn
       cargo run --example demo -- WH-1000XM5 64

3. Before a pull request run `cargo fmt`, `cargo clippy --all-targets` and `cargo test --lib`. GitHub checks the same.

[AGENTS.md](AGENTS.md) has a map of the code and the rules it follows. They are the same for people and for agents.

## Translations

The Russian texts are checked by a native speaker. The other languages were translated by AI and wait for somebody who speaks them. Texts are in `src/lang`, one file per language.

To fix one, edit the file. To add one, copy `en.rs`, translate it and list it in `src/lang/mod.rs`. `cargo test --lib lang` checks the placeholders and `cargo test --lib every_language_fits` checks that nothing gets cut off. To see how it looks:

    cargo run --example snapshot -- pictures de

## Headphones

If your model works, say so [in an issue](https://github.com/megatocha/BudsBar/issues/new?template=headphones.yml): so far only Buds2 Pro have been tested. If it doesn't, attach the text from "Copy report" in the settings.

A model that is shown with a wrong shape or battery life is one line in `src/models.rs`. A brand with its own protocol is a new file in `src/sources`: it takes bytes and returns `Status`, and it needs a test with a recorded frame. Remove serial numbers and addresses from it.

## Checking the forecast

1. Create an empty file `history.txt` in `%APPDATA%\BudsBar` and restart BudsBar. From now on it writes down every change of the charge. The file stays on your computer.
2. Use the headphones for a few days, better down to the last percents.
3. Compare what the forecast promised with what happened:

       cargo run --example accuracy

If you change `src/forecast.rs`, show this table before and after.

## Releases

Only maintainers make them, see [docs/publishing.ru.md](docs/publishing.ru.md) (in Russian).
